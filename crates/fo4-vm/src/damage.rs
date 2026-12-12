//! The damage model (`spec/damage.md`): a hit's health loss from its damage
//! and the target's resistance, health as damage on the actor-value store,
//! death, `IsDead`, condition 46 and `Kill`, with the actor-value store
//! (`crate::avstore`) and the inventory model (`crate::invstore`) on.
//!
//! Off by default (`quest_run --damage-model`). What is measured and what
//! is not:
//!
//! - **Measured** (E2, `rules::DAMAGE_PHYSICAL_E2`; its one-hit reading
//!   confirmed by DM1's hit events): an actor's ordinary hit of physical
//!   damage on the player loses `D·(0.15·D/R)^0.365` of the player's health,
//!   D the loss at resistance 0 (6.6 in E2) and R the player's damage
//!   resistance, at R 0 and 10 to 100 ([`Formula::E2`], [`within_e2`]).
//! - **Measured** (DM1, each behind its own switch, within DM1's cases):
//!   an actor's melee hit on the player with a weapon record has
//!   `D = 0.825 × base`, a power attack 1.5 × that
//!   (`rules::DAMAGE_MELEE_WEAPON_DM1`); the formula with the multiplier
//!   held to the settings' bounds, the settings read from the data, at
//!   DM1's D and R ([`within_dm1`], `rules::DAMAGE_PHYSICAL_FORMULA_DM1`);
//!   the player's worn armour ratings added to its resistance
//!   (`rules::DAMAGE_ARMOUR_RATING_DM1`); death at 0 health of an actor
//!   other than the player that no alias holds
//!   (`rules::DAMAGE_DEATH_AT_ZERO_DM1`); `Kill` on such an actor
//!   (`rules::DAMAGE_KILL_DM1`); a placed actor with record flag 0x200
//!   dead at the start (`rules::DAMAGE_DEAD_AT_START_FLAG_DM1`); a death's
//!   `OnDying` then `OnDeath` (`rules::DAMAGE_DEATH_EVENTS_DM1`; the
//!   game's 3.2 s between them is not kept).
//! - **Pending**, each behind its own switch: the loss as damage on the
//!   health actor value (`rules::DAMAGE_HIT_HEALTH`, with the model), the
//!   formula outside what E2 and DM1 measured and its bounds
//!   (`rules::DAMAGE_PHYSICAL_OUTSIDE`, `rules::DAMAGE_REDUCTION_BOUNDS`),
//!   other damage types with the caller's settings
//!   (`rules::DAMAGE_TYPED_FORMULA`), worn armour added to the resistance
//!   of other targets and types (`rules::DAMAGE_ARMOUR_SUM`), the player's
//!   death at 0 health (`rules::DAMAGE_DEATH_AT_ZERO`), the living state
//!   at the start without the flag (`rules::DAMAGE_ALIVE_AT_START`), the
//!   `OnHit` the model's hits raise (`rules::DAMAGE_MODEL_EVENTS`), and the
//!   player's shots by a model fitted after DM1's data
//!   (`rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO`).
//! - **Undetermined** (the reason named): a weapon hit not given as a melee
//!   hit, the player's hits at a resistance above 0 (DM1: twice the
//!   record's damage at 0, unexplained), a damage type the caller does not
//!   name (radiation among them), critical hits (never assumed), where a
//!   hit lands and what it does to the limb conditions (each named limb
//!   condition is left open by a hit), essential and protected actors (not
//!   read: an actor an alias holds is left open at 0 health and by
//!   `Kill`), and `Resurrect`.
use crate::{
    avstore::{Holder, Role, Used},
    data::key_record,
    effects::Eval,
    fight::{self, Raised},
    host::{NativeCall, Reply},
    rules,
    world::{ObjId, Val, World},
    Vm,
};
use fo4_core::Budget;
use fo4_plugin::{damage as rec, typed::Store, FormKey};
use std::collections::{BTreeMap, BTreeSet};

type E = Box<dyn std::error::Error>;

/// E2's settings, read in the running game in the same run (f32 values as
/// the game holds them): the physical damage factor, the armour reduction
/// exponent and the reduction's bounds.
pub const E2_FACTOR: f64 = 0.150_000_005_960_464_48;
pub const E2_EXPONENT: f64 = 0.365_000_009_536_743_16;
pub const E2_MIN: f64 = 0.050_000_000_745_058_06;
pub const E2_MAX: f64 = 0.990_000_009_536_743_2;
/// E2's calibrated D: the loss of one hit at resistance 0.
pub const E2_D: f64 = 6.599_998_474_121_094;
/// The resistances E2 read above 0: the formula is measured from 10 to 100.
pub const E2_LOW: f64 = 10.0;
pub const E2_HIGH: f64 = 100.0;
/// How near a hit's D must be to E2's to be E2's hit.
pub const E2_D_TOLERANCE: f64 = 1e-3;

/// DM1 (results/dm1-windows-2026-12-06.json, row 2): a melee hit's loss
/// at resistance 0 over its weapon record's base damage, 0.825 for bases
/// 8, 14 and 23 (35, 21 and 21 single plain hits).
pub const DM1_MELEE_FACTOR: f64 = 0.825;
/// DM1: a power attack's loss over a plain hit's (9.9, 17.325, 28.4625).
pub const DM1_POWER_FACTOR: f64 = 1.5;
/// DM1 (`damage_melee_weapon_dm1_v1`): a melee hit's D from its weapon
/// record's base damage, [`DM1_MELEE_FACTOR`] times the base, a power
/// attack [`DM1_POWER_FACTOR`] times that.
pub fn melee_d(base_damage: u16, power: bool) -> f64 {
    let mut d = DM1_MELEE_FACTOR * f64::from(base_damage);
    if power {
        d *= DM1_POWER_FACTOR;
    }
    d
}
/// The D DM1 measured at every resistance it set (0, 1, 10, 12, 50, 100,
/// 200, 10000): E2's weapon's plain hit and its power hit.
pub const DM1_D_ALL_R: [f64; 2] = [6.6, 9.9];
/// The D DM1 measured at resistance 0 only: the other two weapons' plain
/// and power hits.
pub const DM1_D_ZERO_R: [f64; 4] = [11.55, 17.325, 18.975, 28.4625];
/// The resistances DM1 covered above 0, from the upper bound (R 1, 0.99 D)
/// to the lower one (R 10000, 0.05 D).
pub const DM1_LOW: f64 = 1.0;
pub const DM1_HIGH: f64 = 10000.0;

/// A loss formula: `D·clamp((factor·D/R)^exponent, min, max)`, D at R 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Formula {
    pub factor: f64,
    pub exponent: f64,
    pub min: f64,
    pub max: f64,
}

impl Formula {
    /// E2's formula and settings.
    pub const E2: Formula = Formula {
        factor: E2_FACTOR,
        exponent: E2_EXPONENT,
        min: E2_MIN,
        max: E2_MAX,
    };
    /// The loss of a hit of damage `d` (the loss at resistance 0) at
    /// resistance `r`, and whether a bound held the reduction factor.
    pub fn loss(&self, d: f64, r: f64) -> Result<(f64, bool), &'static str> {
        if !(d.is_finite() && d >= 0.0) {
            return Err("a damage that is not a finite amount of 0 or more");
        }
        if !(r.is_finite() && r >= 0.0) {
            return Err("a negative resistance: not measured");
        }
        if r == 0.0 || d == 0.0 {
            return Ok((d, false));
        }
        let raw = (self.factor * d / r).powf(self.exponent);
        let k = raw.clamp(self.min, self.max);
        Ok((d * k, k != raw))
    }
}

/// E2's loss of a hit of damage `d` at resistance `r`.
pub fn e2_loss(d: f64, r: f64) -> Option<f64> {
    Formula::E2.loss(d, r).ok().map(|x| x.0)
}

/// Whether a physical hit lies within DM1's cases: an actor other than the
/// player hits the player, and its D and R are among those DM1 measured
/// ([`DM1_D_ALL_R`] at R 0 or 1 to 10000, [`DM1_D_ZERO_R`] at R 0).
pub fn within_dm1(
    attacker_is_player: bool,
    target_is_player: bool,
    d: f64,
    r: f64,
) -> Result<(), &'static str> {
    if attacker_is_player {
        return Err(
            "the player as the attacker: DM1's formula rows are an actor's hits on the player",
        );
    }
    if !target_is_player {
        return Err("a target other than the player: DM1 measured the player's loss");
    }
    let near = |x: &f64| (d - x).abs() <= E2_D_TOLERANCE;
    if DM1_D_ALL_R.iter().any(near) {
        if r == 0.0 || (DM1_LOW..=DM1_HIGH).contains(&r) {
            return Ok(());
        }
        return Err("a resistance outside DM1's (0, and 1 to 10000)");
    }
    if DM1_D_ZERO_R.iter().any(near) {
        if r == 0.0 {
            return Ok(());
        }
        return Err("this D was measured by DM1 at resistance 0 only");
    }
    Err("a damage DM1 did not measure (6.6 and 9.9 at every resistance; 11.55, 17.325, 18.975 and 28.4625 at 0)")
}

/// Whether settings read from the data are the ones DM1 and E2 read in the
/// running game (f32 0.15, 0.365, 0.05 and 0.99): DM1's rows hold only
/// with them.
pub fn dm1_settings(f: &Formula) -> bool {
    *f == Formula::E2
}

/// Whether a physical hit lies within E2's conditions: an actor other
/// than the player hits the player, its D is E2's and R is 0 or 10 to
/// 100.
pub fn within_e2(
    attacker_is_player: bool,
    target_is_player: bool,
    d: f64,
    r: f64,
) -> Result<(), &'static str> {
    if attacker_is_player {
        return Err("the player as the attacker: E2 measured an actor's hits on the player");
    }
    if !target_is_player {
        return Err("a target other than the player: E2 measured the player's loss");
    }
    if (d - E2_D).abs() > E2_D_TOLERANCE {
        return Err("a damage other than E2's (6.6 lost at resistance 0)");
    }
    if !(r == 0.0 || (E2_LOW..=E2_HIGH).contains(&r)) {
        return Err("a resistance outside E2's (0, and 10 to 100)");
    }
    Ok(())
}

/// One damage type the caller names (`--damage-type DMGT AVIF F E MIN
/// MAX`): its resistance actor value and the settings of its formula.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeRule {
    pub damage_type: FormKey,
    pub resist: FormKey,
    pub formula: Formula,
}

/// The model's switches, each off by default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Switches {
    /// `--damage-melee-weapon` (DM1).
    pub melee_weapon: bool,
    /// `--damage-formula-dm1` (DM1, with `--damage-settings`).
    pub formula_dm1: bool,
    /// `--damage-settings FACTOR EXPONENT MIN MAX`: the game settings of
    /// the physical formula, by editor ID, named by the caller.
    pub settings: Option<[String; 4]>,
    /// `--damage-armour-rating` (DM1).
    pub armour_rating: bool,
    /// `--damage-dead-at-start-flag` (DM1).
    pub dead_at_start_flag: bool,
    /// `--damage-player-shot-factor-two` (pending, fitted after DM1).
    pub player_factor_two: bool,
    /// `--damage-model`: hits computed, the loss as health damage.
    pub model: bool,
    /// `--damage-resist-av PLUGIN:OBJECTID`: the damage resistance actor
    /// value (physical damage), named by the caller.
    pub resist: Option<FormKey>,
    /// `--damage-type DMGT AVIF F E MIN MAX` (repeated).
    pub types: Vec<TypeRule>,
    /// `--damage-limb-condition PLUGIN:OBJECTID` (repeated): the limb
    /// condition actor values a hit leaves open.
    pub limbs: Vec<FormKey>,
    /// `--damage-outside-e2`.
    pub outside_e2: bool,
    /// `--damage-armour`.
    pub armour: bool,
    /// `--damage-death-at-zero`.
    pub death_at_zero: bool,
    /// `--damage-kill-native`.
    pub kill_native: bool,
    /// `--damage-alive-at-start`.
    pub alive_at_start: bool,
    /// `--damage-events`.
    pub events: bool,
    /// `--damage-death-by-hit` (pending, not measured).
    pub death_by_hit: bool,
}

pub(crate) const FLAGS: [(&str, &str); 12] = [
    ("--damage-outside-e2", "physical damage outside what E2 and DM1 measured, by an attacker other than the player, follows the formula, the multiplier held to 0.05 and 0.99 (pending)"),
    ("--damage-armour", "the worn armours' ratings, or their amounts of the damage type, add to the resistance actor value of a target other than the player and for typed damage (pending)"),
    ("--damage-death-at-zero", "an actor whose health a script's value change takes to 0 or less dies (DM1, measured for an actor other than the player; the player's death pending); one an alias holds is left open"),
    ("--damage-kill-native", "Actor.Kill makes its receiver dead, the argument the killer (DM1, measured); one an alias holds is left open"),
    ("--damage-alive-at-start", "the player and the placed actors without record flag 0x200 are alive at the start (pending)"),
    ("--damage-events", "a hit the model computes raises OnHit (pending), a death it decides OnDying then OnDeath (DM1, measured, without the game's 3.2 s between them)"),
    ("--damage-melee-weapon", "an actor's melee hit on the player has D 0.825 times its weapon record's base damage, a power attack 1.5 times that (DM1, measured)"),
    ("--damage-formula-dm1", "an actor's physical hit on the player follows the formula with the multiplier held to the settings' bounds, the settings read from the data, at DM1's D and R (DM1, measured)"),
    ("--damage-armour-rating", "the player's worn untemplated armours' ratings add to its damage resistance for a physical hit (DM1, measured)"),
    ("--damage-dead-at-start-flag", "a placed actor whose record carries header flag 0x200 is dead at the start (DM1, measured)"),
    ("--damage-player-shot-factor-two", "the player's shot loses twice its weapon's damage reduced by the formula, a model fitted after DM1's data (pending)"),
    ("--damage-death-by-hit", "a hit that takes an actor's health to 0 or less kills it (pending, not measured: DM1 killed by DamageValue and Kill)"),
];

fn key_arg(a: &[String], i: usize, usage: &'static str) -> Result<FormKey, &'static str> {
    a.get(i)
        .and_then(|k| crate::player::parse_key(k))
        .ok_or(usage)
}

fn num(a: &[String], i: usize, usage: &'static str) -> Result<f64, &'static str> {
    a.get(i)
        .and_then(|x| x.parse::<f64>().ok())
        .filter(|x| x.is_finite())
        .ok_or(usage)
}

impl Switches {
    /// Takes the switches out of `a` (the stage sweep's, `cond_blockers`'
    /// and `quest_run`'s command lines).
    pub fn take(a: &mut Vec<String>) -> Result<Self, &'static str> {
        let mut s = Self::default();
        let mut flag = |name: &str| {
            let on = a.iter().any(|x| x == name);
            a.retain(|x| x != name);
            on
        };
        s.model = flag("--damage-model");
        s.outside_e2 = flag("--damage-outside-e2");
        s.armour = flag("--damage-armour");
        s.death_at_zero = flag("--damage-death-at-zero");
        s.kill_native = flag("--damage-kill-native");
        s.alive_at_start = flag("--damage-alive-at-start");
        s.events = flag("--damage-events");
        s.melee_weapon = flag("--damage-melee-weapon");
        s.formula_dm1 = flag("--damage-formula-dm1");
        s.armour_rating = flag("--damage-armour-rating");
        s.dead_at_start_flag = flag("--damage-dead-at-start-flag");
        s.player_factor_two = flag("--damage-player-shot-factor-two");
        s.death_by_hit = flag("--damage-death-by-hit");
        if let Some(i) = a.iter().position(|x| x == "--damage-settings") {
            let usage =
                "--damage-settings FACTOR EXPONENT MIN MAX (four game settings by editor ID)";
            let v: Vec<String> = a.get(i + 1..i + 5).ok_or(usage)?.to_vec();
            if v.iter().any(|x| x.starts_with("--")) {
                return Err(usage);
            }
            s.settings = Some([v[0].clone(), v[1].clone(), v[2].clone(), v[3].clone()]);
            a.drain(i..i + 5);
        }
        if let Some(i) = a.iter().position(|x| x == "--damage-resist-av") {
            s.resist = Some(key_arg(a, i + 1, "--damage-resist-av PLUGIN:OBJECTID")?);
            a.drain(i..i + 2);
        }
        while let Some(i) = a.iter().position(|x| x == "--damage-type") {
            let usage = "--damage-type DMGT AVIF FACTOR EXPONENT MIN MAX (DMGT and AVIF as PLUGIN:OBJECTID)";
            let t = TypeRule {
                damage_type: key_arg(a, i + 1, usage)?,
                resist: key_arg(a, i + 2, usage)?,
                formula: Formula {
                    factor: num(a, i + 3, usage)?,
                    exponent: num(a, i + 4, usage)?,
                    min: num(a, i + 5, usage)?,
                    max: num(a, i + 6, usage)?,
                },
            };
            if t.formula.min > t.formula.max {
                return Err(usage);
            }
            s.types.push(t);
            a.drain(i..i + 7);
        }
        while let Some(i) = a.iter().position(|x| x == "--damage-limb-condition") {
            s.limbs.push(key_arg(
                a,
                i + 1,
                "--damage-limb-condition PLUGIN:OBJECTID",
            )?);
            a.drain(i..i + 2);
        }
        if !s.model && s != Self::default() {
            return Err("the damage model's switches need --damage-model");
        }
        if s.model && s.resist.is_none() {
            return Err("--damage-model needs --damage-resist-av PLUGIN:OBJECTID");
        }
        if s.formula_dm1 && s.settings.is_none() {
            return Err("--damage-formula-dm1 needs --damage-settings FACTOR EXPONENT MIN MAX");
        }
        if s.death_by_hit && !s.death_at_zero {
            return Err("--damage-death-by-hit needs --damage-death-at-zero");
        }
        Ok(s)
    }
    /// Whether the model is on.
    pub fn any(&self) -> bool {
        self.model
    }
    /// The number of command-line words the switches took.
    pub fn words(&self) -> usize {
        [
            self.model,
            self.outside_e2,
            self.armour,
            self.death_at_zero,
            self.kill_native,
            self.alive_at_start,
            self.events,
            self.melee_weapon,
            self.formula_dm1,
            self.armour_rating,
            self.dead_at_start_flag,
            self.player_factor_two,
            self.death_by_hit,
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
            + 5 * usize::from(self.settings.is_some())
            + 2 * usize::from(self.resist.is_some())
            + 7 * self.types.len()
            + 2 * self.limbs.len()
    }
    /// The census lines of the switches on.
    pub fn census_lines(&self) -> Vec<String> {
        if !self.model {
            return Vec::new();
        }
        let mut out = vec![
            "switch: the damage model: a hit's loss by E2 where E2 measured it (an actor's physical hit on the player, D 6.6, resistance 0 or 10 to 100), taken off the target's health as damage (pending), the resistance the caller's actor value (--damage-model, --damage-resist-av)".to_string(),
        ];
        for ((s, what), on) in FLAGS.iter().zip([
            self.outside_e2,
            self.armour,
            self.death_at_zero,
            self.kill_native,
            self.alive_at_start,
            self.events,
            self.melee_weapon,
            self.formula_dm1,
            self.armour_rating,
            self.dead_at_start_flag,
            self.player_factor_two,
            self.death_by_hit,
        ]) {
            if on {
                out.push(format!("switch: {what} ({s})"));
            }
        }
        if self.settings.is_some() {
            out.push("assumption from the command line: the four game settings of the physical formula (factor, exponent, lower and upper bound of the multiplier), named by the caller (--damage-settings)".to_string());
        }
        if !self.types.is_empty() {
            out.push(format!(
                "switch: {} damage type(s) the caller names follow E2's formula with the caller's settings and resistance actor value (pending; --damage-type)",
                self.types.len()
            ));
        }
        if !self.limbs.is_empty() {
            out.push(format!(
                "switch: {} limb condition actor value(s) the caller names, left open by each hit (--damage-limb-condition)",
                self.limbs.len()
            ));
        }
        out
    }
}

/// What a hit carries.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// No damage given (`--assume-hit`).
    Unknown,
    /// Physical damage of this D (the loss at resistance 0).
    Physical(f64),
    /// Damage of a damage type (DMGT) of this D.
    Typed(FormKey, f64),
    /// A weapon record's damage.
    Weapon(FormKey),
    /// A melee hit with a weapon record, a power attack when `true`
    /// (`--assume-attack ... melee|melee-power WEAPON`).
    Melee(FormKey, bool),
}

impl Kind {
    fn text(&self) -> String {
        match self {
            Kind::Unknown => "no damage given".into(),
            Kind::Physical(d) => format!("physical D {d}"),
            Kind::Typed(_, d) => format!("typed D {d}"),
            Kind::Weapon(_) => "a weapon record".into(),
            Kind::Melee(_, false) => "a melee hit of a weapon record".into(),
            Kind::Melee(_, true) => "a melee power attack of a weapon record".into(),
        }
    }
}

/// The model's state (kept in [`World`]).
#[derive(Debug, Default)]
pub struct Damage {
    pub sw: Switches,
    /// Actors the model has dead, with the rule that killed them.
    pub dead: BTreeMap<ObjId, &'static str>,
    /// Actors whose living state the model leaves open, with the reason.
    pub open: BTreeMap<ObjId, &'static str>,
    /// Deaths waiting for their events (`rules::DAMAGE_MODEL_EVENTS`):
    /// (actor, killer).
    pub deaths: Vec<(ObjId, Option<ObjId>)>,
    /// Actors a script's value change took to 0 health or less, settled
    /// after the job.
    pub zero: Vec<(ObjId, Option<ObjId>)>,
    /// `Kill` calls (receiver, killer), settled after the job.
    pub kills: Vec<(ObjId, Option<ObjId>)>,
    /// The physical formula's settings read from the game settings the
    /// caller names (`--damage-settings`): `Err` when one could not be
    /// read.
    pub settings: Option<Result<Formula, String>>,
    /// (real-time second, the hit's line), in order.
    pub lines: Vec<(f64, String)>,
    pub counts: BTreeMap<String, u64>,
    /// Rules relied on outside a caller's action, taken by the host.
    pub used: Vec<&'static str>,
}

impl Damage {
    pub fn count(&mut self, k: impl Into<String>) {
        *self.counts.entry(k.into()).or_default() += 1;
    }
    fn using(&mut self, r: &'static str) {
        if !self.used.contains(&r) {
            self.used.push(r);
        }
    }
}

/// The holder of an object's actor values: the player, or a placed
/// reference by its record.
pub fn holder(w: &World, o: ObjId) -> Option<Holder> {
    if w.player == Some(o) {
        return Some(Holder::Player);
    }
    w.objects
        .get(o)?
        .key
        .as_deref()
        .and_then(key_record)
        .map(Holder::Ref)
}

/// The reason a placed actor with record flag 0x200 gives.
pub const FLAG_OPEN: &str =
    "the actor's record carries header flag 0x200, whose meaning is not read";

/// Whether a placed actor is alive at the start of a new game under
/// `rules::DAMAGE_ALIVE_AT_START`: alive without record flag 0x200, open
/// with it.
pub fn alive_at_start(store: &Store, max: u64, k: &FormKey) -> Result<bool, &'static str> {
    if store.signature(k) != Some(*b"ACHR") {
        return Err("not a placed actor");
    }
    let r = store
        .raw(k, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the placed actor's record could not be read")?;
    if r.flags & 0x200 != 0 {
        return Err(FLAG_OPEN);
    }
    Ok(true)
}

/// Whether a placed actor's record carries header flag 0x200 (DM1: 7 of 7
/// such actors read dead at the start, `rules::DAMAGE_DEAD_AT_START_FLAG_DM1`).
pub fn start_flag(store: &Store, max: u64, k: &FormKey) -> Result<bool, &'static str> {
    if store.signature(k) != Some(*b"ACHR") {
        return Err("not a placed actor");
    }
    let r = store
        .raw(k, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the placed actor's record could not be read")?;
    Ok(r.flags & 0x200 != 0)
}

/// Whether the model has the actor dead, and the rule the answer rests on.
pub fn is_dead(
    store: &Store,
    max: u64,
    w: &World,
    o: ObjId,
) -> Result<(bool, &'static str), &'static str> {
    if let Some(r) = w.damage.dead.get(&o) {
        return Ok((true, r));
    }
    if w.fights.dead.contains(&o) {
        return Ok((true, rules::DEAD_STATE));
    }
    if let Some(why) = w.damage.open.get(&o) {
        return Err(why);
    }
    if w.damage.sw.dead_at_start_flag && w.player != Some(o) {
        let k = w.objects[o].key.as_deref().and_then(key_record);
        if let Some(k) = k {
            if start_flag(store, max, &k) == Ok(true) {
                return Ok((true, rules::DAMAGE_DEAD_AT_START_FLAG_DM1));
            }
        }
    }
    if !w.damage.sw.alive_at_start {
        return Err(
            "whether the actor lives at the start is not in the model (--damage-alive-at-start)",
        );
    }
    if w.player == Some(o) {
        return Ok((false, rules::DAMAGE_ALIVE_AT_START));
    }
    let k = w.objects[o]
        .key
        .as_deref()
        .and_then(key_record)
        .ok_or("not a placed actor of the records")?;
    alive_at_start(store, max, &k).map(|_| (false, rules::DAMAGE_ALIVE_AT_START))
}

/// The natives the model answers or changes.
pub const NATIVES: [&str; 3] = ["actor.isdead", "actor.kill", "actor.resurrect"];

/// `IsDead`, `Kill` and `Resurrect` under the model; `None` leaves the
/// call to the other hosts, as before.
pub fn native(store: &Store, max: u64, c: &NativeCall, w: &mut World) -> Option<Reply> {
    if !w.damage.sw.model {
        return None;
    }
    let full = c.full_name();
    if !NATIVES.contains(&full.as_str()) {
        return None;
    }
    let Some(Val::Object(o)) = c.receiver.clone() else {
        return None;
    };
    match full.as_str() {
        "actor.isdead" => match is_dead(store, max, w, o) {
            Ok((_, rule)) if w.preset.holds(rule) => {
                w.damage.count(format!(
                    "IsDead not answered by the model: the measured preset holds {rule}"
                ));
                None
            }
            Ok((v, rule)) => {
                w.damage.using(rule);
                w.damage.count(format!("IsDead answered by the model: {v}"));
                Some(Reply::Value(Val::Bool(v)))
            }
            Err(why) => {
                w.damage
                    .count(format!("IsDead not answered by the model: {why}"));
                None
            }
        },
        "actor.kill" if w.damage.sw.kill_native => {
            let killer = match c.args.first() {
                Some(Val::Object(k)) => Some(*k),
                _ => None,
            };
            if w.damage.dead.contains_key(&o) {
                w.damage.count("Kill on an actor the model has dead");
            } else {
                // Settled after the job (`deliver`): whether an alias holds
                // the actor is read there. Until then its state is open.
                w.damage.kills.push((o, killer));
                w.damage.open.insert(o, KILL_SETTLING);
                w.damage.count("Kill: settled after the job");
            }
            Some(Reply::Value(Val::None))
        }
        "actor.resurrect" => {
            if w.damage.dead.remove(&o).is_some() {
                w.damage.open.insert(o, "Resurrect is not modelled");
            }
            w.damage
                .count("Resurrect: not modelled, the living state open");
            None
        }
        _ => None,
    }
}

/// The living state of an actor a `Kill` of the running job named.
pub const KILL_SETTLING: &str = "a Kill of the running job is settled after it";
/// The living state of an actor an alias holds after `Kill` or at 0 health.
pub const ALIAS_HELD: &str = "an alias holds the actor: DM1's essential aliased actor bled out and did not die, a plain one died; whether it is essential is not read";

/// After a script's actor-value native: a change of an actor's health
/// that leaves it at 0 or less is settled as a death after the job
/// (`rules::DAMAGE_DEATH_AT_ZERO`); a value the store leaves open leaves
/// the living state open.
pub fn after_value_change(store: &Store, max: u64, c: &NativeCall, w: &mut World) {
    let sw = &w.damage.sw;
    if !(sw.model && sw.death_at_zero) {
        return;
    }
    let full = c.full_name();
    if !matches!(
        full.as_str(),
        "objectreference.setvalue"
            | "objectreference.damagevalue"
            | "objectreference.modvalue"
            | "objectreference.restorevalue"
    ) {
        return;
    }
    let Some(Val::Object(o)) = c.receiver.clone() else {
        return;
    };
    let Some(Val::Object(av)) = c.args.first().cloned() else {
        return;
    };
    let Some(hk) = w.runstate.avs.roles.get(&Role::Health).cloned() else {
        return;
    };
    if w.objects.get(av).and_then(|x| x.key.as_deref()) != Some(hk.as_str()) {
        return;
    }
    if w.damage.dead.contains_key(&o) {
        return;
    }
    let Some(who) = holder(w, o) else { return };
    let mut used = Used::new();
    match w.runstate.avs.value(store, max, &who, &hk, &mut used) {
        Ok(h) if h <= 0.0 => {
            w.damage.zero.push((o, None));
            w.damage
                .count("a script's change took an actor's health to 0 or less");
        }
        Ok(_) => {
            w.damage.open.remove(&o);
        }
        Err(_) => {
            w.damage.open.insert(
                o,
                "a script changed its health to a value the store leaves open",
            );
        }
    }
}

/// Why a hit's death is left open without its pending rule.
pub const HIT_DEATH_OPEN: &str = "a hit took the actor's health to 0 or less: death by a hit is not measured (DM1 killed by DamageValue and Kill; --damage-death-by-hit, pending)";

/// Decides the death of an actor at 0 health or less: by a script's value
/// change (`rules::DAMAGE_DEATH_AT_ZERO_DM1`, the player's
/// `rules::DAMAGE_DEATH_AT_ZERO`) or by a hit (`rules::DAMAGE_DEATH_BY_HIT`,
/// pending): dead, or open when an alias holds it or the rule is held.
fn settle_zero(
    vm: &mut Vm<'_>,
    store: &Store,
    o: ObjId,
    killer: Option<ObjId>,
    by_hit: bool,
    used: &mut Used,
) -> bool {
    if by_hit && !vm.world.damage.sw.death_by_hit {
        vm.world.damage.open.insert(o, HIT_DEATH_OPEN);
        vm.world
            .damage
            .count("deaths\tleft open at 0 health: death by a hit is not measured");
        return false;
    }
    let rule = if by_hit {
        rules::DAMAGE_DEATH_BY_HIT
    } else if vm.world.player != Some(o) {
        let (aliases, open) = crate::player::holders_of(vm, store, o);
        if !aliases.is_empty() || open > 0 {
            vm.world.damage.open.insert(
                o,
                "an alias holds the actor at 0 health: whether it dies (an essential or protected actor) is not read",
            );
            vm.world
                .damage
                .count("deaths\tleft open: an alias holds the actor at 0 health");
            return false;
        }
        rules::DAMAGE_DEATH_AT_ZERO_DM1
    } else {
        rules::DAMAGE_DEATH_AT_ZERO
    };
    if by_hit && vm.world.player != Some(o) {
        let (aliases, open) = crate::player::holders_of(vm, store, o);
        if !aliases.is_empty() || open > 0 {
            vm.world.damage.open.insert(o, ALIAS_HELD);
            vm.world
                .damage
                .count("deaths\tleft open: an alias holds the actor at 0 health");
            return false;
        }
    }
    if vm.world.preset.holds(rule) {
        vm.world.damage.open.insert(o, crate::preset::HELD);
        vm.world.damage.count(format!(
            "deaths\tleft open at 0 health: the measured preset holds {rule}"
        ));
        return false;
    }
    used.insert(rule);
    vm.world.damage.dead.insert(o, rule);
    vm.world.damage.open.remove(&o);
    vm.world.damage.count("deaths\tat 0 health");
    if vm.world.damage.sw.events {
        vm.world.damage.deaths.push((o, killer));
    }
    true
}

/// Whether the model has work for the step after a job.
pub fn waiting(w: &World) -> bool {
    !w.damage.zero.is_empty() || !w.damage.deaths.is_empty() || !w.damage.kills.is_empty()
}

/// Decides a `Kill` (`rules::DAMAGE_KILL_DM1`): dead, the killer as given,
/// or open when an alias holds the actor.
fn settle_kill(vm: &mut Vm<'_>, store: &Store, o: ObjId, killer: Option<ObjId>, used: &mut Used) {
    if vm.world.damage.dead.contains_key(&o) {
        vm.world.damage.count("Kill on an actor the model has dead");
        return;
    }
    if vm.world.player != Some(o) {
        let (aliases, open) = crate::player::holders_of(vm, store, o);
        if !aliases.is_empty() || open > 0 {
            vm.world.damage.open.insert(o, ALIAS_HELD);
            vm.world
                .damage
                .count("Kill: left open, an alias holds the actor");
            return;
        }
    } else {
        vm.world.damage.open.insert(
            o,
            "Kill on the player: DM1 killed placed and aliased actors only",
        );
        vm.world.damage.count("Kill: left open, the player");
        return;
    }
    used.insert(rules::DAMAGE_KILL_DM1);
    vm.world.damage.dead.insert(o, rules::DAMAGE_KILL_DM1);
    vm.world.damage.open.remove(&o);
    vm.world.damage.count("Kill: the actor is dead");
    if vm.world.damage.sw.events {
        vm.world.damage.deaths.push((o, killer));
    }
}

/// Settles the `Kill`s and the deaths a script's value change brought and
/// delivers the model's deaths' events (`rules::DAMAGE_DEATH_EVENTS_DM1`).
pub fn deliver(vm: &mut Vm<'_>, store: &Store, b: &Budget) -> Result<Vec<Raised>, E> {
    let mut used = Used::new();
    for (o, killer) in std::mem::take(&mut vm.world.damage.kills) {
        settle_kill(vm, store, o, killer, &mut used);
    }
    for (o, killer) in std::mem::take(&mut vm.world.damage.zero) {
        if !vm.world.damage.dead.contains_key(&o) {
            settle_zero(vm, store, o, killer, false, &mut used);
        }
    }
    let mut out = Vec::new();
    for (o, killer) in std::mem::take(&mut vm.world.damage.deaths) {
        // A death by a script's value change (killer none) or by `Kill`
        // (the killer as given): DM1's one OnDying, then one OnDeath.
        used.insert(rules::DAMAGE_DEATH_EVENTS_DM1);
        out.push(fight::death_by(vm, store, o, killer, b)?);
    }
    for u in std::mem::take(&mut vm.world.damage.used) {
        used.insert(u);
    }
    vm.rules.extend(used);
    Ok(out)
}

/// The resistance and the loss a hit computes, and the rules each rests
/// on.
struct Calc {
    d: f64,
    r: f64,
    loss: f64,
    rules: Vec<&'static str>,
}

/// The armours `who` wears (ARMO), by record; an error when the worn
/// state of one it may wear is open.
fn worn_armours(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    used: &mut Used,
) -> Result<Vec<FormKey>, &'static str> {
    let crate::runstate::RunState { items, avs, .. } = &mut w.runstate;
    if !items.on {
        return Err(
            "the inventory model is off: what the target wears is not known (--inventories)",
        );
    }
    let inv = items.held(store, max, who, Some(&mut *avs), used);
    if let Some(why) = inv.all_open {
        return Err(why);
    }
    let keys: BTreeSet<String> = inv
        .counts
        .keys()
        .chain(inv.open.keys())
        .chain(inv.worn.iter())
        .chain(inv.worn_open.keys())
        .cloned()
        .collect();
    let mut out = Vec::new();
    for k in keys {
        let Some(fk) = key_record(&k) else { continue };
        if store.signature(&fk) != Some(*b"ARMO") {
            continue;
        }
        match items.is_worn(store, max, who, &k, Some(&mut *avs), used) {
            Ok(true) => out.push(fk),
            Ok(false) => {}
            Err(why) => return Err(why),
        }
    }
    Ok(out)
}

/// The target's resistance: the resistance actor value, plus the worn
/// armours under `rules::DAMAGE_ARMOUR_SUM` (their rating for physical
/// damage, `dmgt`'s amounts otherwise).
fn resistance(
    store: &Store,
    w: &mut World,
    who: &Holder,
    av: &FormKey,
    dmgt: Option<&FormKey>,
    rules_out: &mut Vec<&'static str>,
    used: &mut Used,
) -> Result<f64, &'static str> {
    let max = store.limits.max_memory;
    let k = crate::bind::record_key(av);
    let base = f64::from(w.runstate.avs.value(store, max, who, &k, used)?);
    let worn = worn_armours(store, max, w, who, used)?;
    if worn.is_empty() {
        return Ok(base);
    }
    // DM1: the player's damage resistance rose by the ratings worn (0, 10,
    // 12) and the loss followed the formula at that sum.
    let dm1 = w.damage.sw.armour_rating && dmgt.is_none() && *who == Holder::Player;
    if !dm1 && !w.damage.sw.armour {
        return Err("the target wears armour: how it adds to the resistance is not established (--damage-armour)");
    }
    let b = Budget::new(max);
    let mut sum = base;
    for a in worn {
        let (r, p) = store
            .raw_with_plugin(&a, &b)
            .ok()
            .flatten()
            .ok_or("a worn armour's record could not be read")?;
        let arm = rec::Armour::decode(&r, store.order(), p, &b)
            .map_err(|_| "a worn armour's record could not be read")?;
        if arm.templated {
            return Err(
                "a worn armour carries an object template: its instance's ratings are not read",
            );
        }
        sum += match dmgt {
            None => f64::from(arm.rating),
            Some(t) => arm
                .typed
                .iter()
                .filter(|x| x.damage_type.as_ref() == Some(t))
                .map(|x| f64::from(x.amount))
                .sum(),
        };
    }
    rules_out.push(if dm1 {
        rules::DAMAGE_ARMOUR_RATING_DM1
    } else {
        rules::DAMAGE_ARMOUR_SUM
    });
    Ok(sum)
}

/// A hit's damage entry points outside the hits PK1 read
/// (`rules::PERK_DAMAGE_OUTSIDE_PK1`, pending): relied on, or, held by the
/// measured preset, the loss left open with `why`.
fn outside_pk1(w: &World, rs: &mut Vec<&'static str>, why: &str) -> Result<(), String> {
    if w.preset.holds(rules::PERK_DAMAGE_OUTSIDE_PK1) {
        return Err(format!(
            "{why}: PK1 did not read it ({}): {}",
            rules::PERK_DAMAGE_OUTSIDE_PK1,
            crate::preset::HELD
        ));
    }
    rs.push(rules::PERK_DAMAGE_OUTSIDE_PK1);
    Ok(())
}

/// What a side's entry point did to a hit: `None` when no entry applied,
/// else whether every entry applied multiplies (functions 3, 13, 14).
type Side = Option<bool>;

fn side(a: &crate::perks::Applied) -> Side {
    (a.entries > 0).then(|| a.functions.iter().all(|f| matches!(f, 3 | 13 | 14)))
}

/// The attacker's damage-dealt entry point on `d` (`crate::perks`): `d`
/// unchanged with the perk model off. `outside`: why this hit is not one
/// PK1 read, if it is not.
fn perk_dealt(
    store: &Store,
    w: &mut World,
    attacker: ObjId,
    d: f64,
    rs: &mut Vec<&'static str>,
    eval: &mut Eval<'_>,
    outside: Option<&str>,
) -> Result<(f64, Side), String> {
    if !w.perks.sw.on {
        return Ok((d, None));
    }
    let a =
        holder(w, attacker).ok_or("the attacker is not a placed actor: its perks are not known")?;
    let site = (
        w.perks.sw.damage_dealt,
        rules::PERK_DAMAGE_DEALT,
        "--perk-damage-dealt",
    );
    let max = store.limits.max_memory;
    let got = crate::perks::apply_point(
        store,
        max,
        w,
        crate::perks::Role::DamageDealt,
        &a,
        d,
        site,
        eval,
    )?;
    if got.entries > 0 {
        if let Some(why) = outside {
            outside_pk1(w, rs, why)?;
        }
        rs.extend(got.rules.iter().copied());
    }
    Ok((got.value, side(&got)))
}

/// The target's damage-taken entry point: on the hit's D before the
/// resistance under PK1's reading (`pre`, `--perk-damage-taken-pre`), else
/// on the loss after it (`--perk-damage-taken`, refuted, kept for old
/// runs). `outside` as for [`perk_dealt`].
#[allow(clippy::too_many_arguments)]
fn perk_taken(
    store: &Store,
    w: &mut World,
    who: &Holder,
    x: f64,
    pre: bool,
    rs: &mut Vec<&'static str>,
    eval: &mut Eval<'_>,
    outside: Option<&str>,
) -> Result<(f64, Side), String> {
    if !w.perks.sw.on {
        return Ok((x, None));
    }
    let site = if pre {
        (
            true,
            rules::PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1,
            "--perk-damage-taken-pre",
        )
    } else if w.perks.sw.damage_taken {
        (true, rules::PERK_DAMAGE_TAKEN, "--perk-damage-taken")
    } else {
        (
            false,
            rules::PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1,
            "--perk-damage-taken-pre",
        )
    };
    let max = store.limits.max_memory;
    let got = crate::perks::apply_point(
        store,
        max,
        w,
        crate::perks::Role::DamageTaken,
        who,
        x,
        site,
        eval,
    )?;
    if got.entries > 0 {
        if let Some(why) = outside {
            outside_pk1(w, rs, why)?;
        }
        rs.extend(got.rules.iter().copied());
    }
    Ok((got.value, side(&got)))
}

/// The attacker's and the target's entries on one hit (PK1 read them
/// apart): outside PK1's hits unless both multiply only.
fn both_sides(w: &World, rs: &mut Vec<&'static str>, a: Side, b: Side) -> Result<(), String> {
    match (a, b) {
        (Some(x), Some(y)) if !(x && y) => outside_pk1(
            w,
            rs,
            "the attacker's and the target's entries on one hit, not all multiplying",
        ),
        _ => Ok(()),
    }
}

/// The resistances PK1's hits with a perk were read at: an actor's hit of
/// D 6.6 (E2's) on the player at R 0 and 50 (part B), the player's shot of
/// D 26 at an actor at R 0 and 200 (part C).
pub const PK1_ACTOR_R: [f64; 2] = [0.0, 50.0];
pub const PK1_PLAYER_R: [f64; 2] = [0.0, 200.0];
/// The player's shot PK1 read: a base of 13, a D of 26 at R 0.
pub const PK1_PLAYER_D: f64 = 26.0;

/// A hit where an entry point applied: within PK1's hits when its own D
/// (`d0`, before the entries) and its resistance are a pair PK1 read
/// ([`PK1_ACTOR_R`], [`PK1_PLAYER_R`]); else outside them
/// (`rules::PERK_DAMAGE_OUTSIDE_PK1`).
fn pk1_hit(w: &World, rs: &mut Vec<&'static str>, ap: bool, d0: f64, r: f64) -> Result<(), String> {
    let read = if ap {
        (d0 - PK1_PLAYER_D).abs() <= E2_D_TOLERANCE && PK1_PLAYER_R.contains(&r)
    } else {
        (d0 - E2_D).abs() <= E2_D_TOLERANCE && PK1_ACTOR_R.contains(&r)
    };
    if read {
        return Ok(());
    }
    outside_pk1(
        w,
        rs,
        "a hit with a perk whose own D or resistance PK1 did not read (an actor's D 6.6 at R 0 and 50, the player's D 26 at R 0 and 200)",
    )
}

/// Why a hit's damage-dealt entry point is outside PK1's hits: PK1 read
/// the player's shots at an actor and an actor's hits on the player.
fn dealt_outside(ap: bool, tp: bool) -> Option<&'static str> {
    (!ap && !tp)
        .then_some("a hit by an actor other than the player on an actor other than the player")
}

/// Why a hit's damage-taken entry point is outside PK1's hits: PK1 read
/// the player as the target.
fn taken_outside(tp: bool) -> Option<&'static str> {
    (!tp).then_some("damage taken by an actor other than the player")
}

/// Why the player's hit at a resistance above 0 is open without the
/// fitted reading.
pub const PLAYER_SHOT: &str = "the player's hit at a resistance above 0: DM1's shots lost twice the weapon's damage at 0 (26 for base 13, 48 for typed 24) and did not follow the formula from that loss (14.3165 at 10 against 18.438), unexplained (--damage-player-shot-factor-two, pending, fitted after the data)";

/// The settings the physical formula reads: the game settings the caller
/// names when read, else E2's (read in E2's run).
fn settings_of(w: &World) -> Result<Formula, String> {
    match &w.damage.settings {
        Some(Ok(f)) => Ok(*f),
        Some(Err(why)) => Err(why.clone()),
        None => Ok(Formula::E2),
    }
}

/// The loss of a physical hit of D `d` at resistance `r` (the target's),
/// and the rule it rests on.
/// `d0` is the hit's D before the perks' entry points, `d` after: the
/// measured domains (E2's, DM1's) are the hit's own D, and the formula
/// takes `d` (PK1: 6.6 at R 50 became 3.3 and lost 0.6122, 12 and lost
/// 3.5664, 8.25 and lost 2.1385). With no entry applied the two are equal.
fn physical_loss(
    w: &World,
    ap: bool,
    tp: bool,
    d0: f64,
    d: f64,
    r: f64,
    rs: &mut Vec<&'static str>,
) -> Result<f64, String> {
    let sw = &w.damage.sw;
    if ap && r > 0.0 {
        if !sw.player_factor_two {
            return Err(PLAYER_SHOT.into());
        }
        // The model fitted after DM1's data: 2 x B x m(B, R), B the half of
        // the loss at 0.
        let f = settings_of(w)?;
        let (half, _) = f.loss(d / 2.0, r)?;
        rs.push(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO);
        return Ok(2.0 * half);
    }
    let (loss, bound) = Formula::E2.loss(d, r)?;
    match within_e2(ap, tp, d0, r) {
        Ok(()) => {
            rs.push(rules::DAMAGE_PHYSICAL_E2);
            Ok(loss)
        }
        Err(why) => {
            if sw.formula_dm1 && within_dm1(ap, tp, d0, r).is_ok() {
                let f = settings_of(w)?;
                if dm1_settings(&f) {
                    rs.push(rules::DAMAGE_PHYSICAL_FORMULA_DM1);
                    return Ok(f.loss(d, r)?.0);
                }
                if !sw.outside_e2 {
                    return Err("the game settings read are not the ones DM1 read (0.15, 0.365, 0.05, 0.99)".into());
                }
            }
            if !sw.outside_e2 {
                return Err(why.into());
            }
            rs.push(rules::DAMAGE_PHYSICAL_OUTSIDE);
            if bound {
                rs.push(rules::DAMAGE_REDUCTION_BOUNDS);
            }
            Ok(loss)
        }
    }
}

/// A weapon record's fields a hit reads.
fn weapon(store: &Store, k: &FormKey) -> Result<rec::Weapon, &'static str> {
    let max = store.limits.max_memory;
    let b = Budget::new(max);
    let (r, p) = store
        .raw_with_plugin(k, &b)
        .ok()
        .flatten()
        .ok_or("the weapon's record could not be read")?;
    rec::Weapon::decode(&r, store.order(), p, &b)
        .map_err(|_| "the weapon's record could not be read")
}

#[allow(clippy::too_many_arguments)]
fn compute(
    store: &Store,
    w: &mut World,
    attacker: ObjId,
    target: ObjId,
    who: &Holder,
    kind: &Kind,
    used: &mut Used,
    eval: &mut Eval<'_>,
) -> Result<Calc, String> {
    let sw = w.damage.sw.clone();
    let ap = w.player == Some(attacker);
    let tp = w.player == Some(target);
    let mut rs = Vec::new();
    match kind {
        Kind::Unknown => Err(
            "the caller's hit gives no damage (--assume-hit): the loss is not determined".into(),
        ),
        Kind::Weapon(k) => {
            let wpn = weapon(store, k)?;
            if !ap {
                return Err(if wpn.templated {
                    "a weapon with an object template: its instance's damage is not read"
                } else if !wpn.typed.is_empty() {
                    "a weapon with typed damage (DAMA): how its record's damage becomes a hit's is not established"
                } else {
                    "how a weapon record's base damage becomes a hit's D is not established for a hit not given as melee (DM1 measured an actor's melee hits: --assume-attack ... melee WEAPON)"
                }
                .into());
            }
            if tp {
                return Err("the player hitting the player".into());
            }
            if !sw.player_factor_two {
                return Err(PLAYER_SHOT.into());
            }
            if wpn.templated {
                return Err(
                    "a weapon with an object template: its instance's damage is not read".into(),
                );
            }
            let f = settings_of(w)?;
            let pre = w.perks.sw.damage_taken_pre;
            match (wpn.base_damage, wpn.typed.as_slice()) {
                (b, []) if b > 0 => {
                    let av = sw.resist.clone().ok_or("no resistance actor value named")?;
                    // PK1: the player's perks on the weapon's base damage
                    // before the resistance (32.5 = 2 x 13 x 1.25 at R 0).
                    let (b, da) =
                        perk_dealt(store, w, attacker, f64::from(b), &mut rs, eval, None)?;
                    let (b, ta) = if pre {
                        perk_taken(store, w, who, b, true, &mut rs, eval, taken_outside(tp))?
                    } else {
                        (b, None)
                    };
                    both_sides(w, &mut rs, da, ta)?;
                    let r = resistance(store, w, who, &av, None, &mut rs, used)?;
                    if da.is_some() || ta.is_some() {
                        pk1_hit(w, &mut rs, ap, 2.0 * f64::from(wpn.base_damage), r)?;
                    }
                    let (half, _) = f.loss(b, r)?;
                    rs.push(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO);
                    let loss = if pre {
                        2.0 * half
                    } else {
                        perk_taken(store, w, who, 2.0 * half, false, &mut rs, eval, None)?.0
                    };
                    Ok(Calc {
                        d: 2.0 * b,
                        r,
                        loss,
                        rules: rs,
                    })
                }
                (0, [t]) => {
                    let dmgt = t
                        .damage_type
                        .clone()
                        .ok_or("a typed damage naming no type")?;
                    let rule = sw
                        .types
                        .iter()
                        .find(|x| x.damage_type == dmgt)
                        .cloned()
                        .ok_or("a damage type the caller does not name (--damage-type): its resistance and settings are not read")?;
                    let typed = Some("a typed hit");
                    let (x, da) = perk_dealt(
                        store,
                        w,
                        attacker,
                        f64::from(t.amount),
                        &mut rs,
                        eval,
                        typed,
                    )?;
                    let (x, ta) = if pre {
                        perk_taken(store, w, who, x, true, &mut rs, eval, typed)?
                    } else {
                        (x, None)
                    };
                    both_sides(w, &mut rs, da, ta)?;
                    let r = resistance(store, w, who, &rule.resist, Some(&dmgt), &mut rs, used)?;
                    let (half, _) = rule.formula.loss(x, r)?;
                    rs.push(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO);
                    rs.push(rules::DAMAGE_TYPED_FORMULA);
                    let loss = if pre {
                        2.0 * half
                    } else {
                        perk_taken(store, w, who, 2.0 * half, false, &mut rs, eval, None)?.0
                    };
                    Ok(Calc {
                        d: 2.0 * x,
                        r,
                        loss,
                        rules: rs,
                    })
                }
                _ => Err(
                    "a weapon with base damage and typed damage, or neither: DM1's shots had one"
                        .into(),
                ),
            }
        }
        Kind::Melee(k, power) => {
            if !sw.melee_weapon {
                return Err("a melee hit's D from its weapon record is DM1's reading (--damage-melee-weapon)".into());
            }
            if ap {
                return Err(
                    "the player's melee hit: DM1 measured an actor's melee hits on the player"
                        .into(),
                );
            }
            if !tp {
                return Err("a melee hit on an actor other than the player: DM1's fight between two actors is reported only".into());
            }
            let wpn = weapon(store, k)?;
            if wpn.templated {
                return Err(
                    "a weapon with an object template: its instance's damage is not read".into(),
                );
            }
            if !wpn.typed.is_empty() {
                return Err(
                    "a melee weapon with typed damage (DAMA): DM1's melee weapons had none".into(),
                );
            }
            if wpn.ammo.is_some() {
                return Err("a weapon naming ammunition: DM1's melee weapons named none".into());
            }
            if wpn.base_damage == 0 {
                return Err("a weapon of base damage 0: DM1's bases were 8, 14 and 23".into());
            }
            let d = melee_d(wpn.base_damage, *power);
            rs.push(rules::DAMAGE_MELEE_WEAPON_DM1);
            physical(store, w, attacker, who, d, ap, tp, rs, used, eval)
        }
        Kind::Physical(d) => physical(store, w, attacker, who, *d, ap, tp, rs, used, eval),
        Kind::Typed(t, d) => {
            let rule = sw
                .types
                .iter()
                .find(|x| x.damage_type == *t)
                .cloned()
                .ok_or("a damage type the caller does not name (--damage-type): its resistance and settings are not read")?;
            let typed = Some("a typed hit");
            let pre = w.perks.sw.damage_taken_pre;
            let (d, da) = perk_dealt(store, w, attacker, *d, &mut rs, eval, typed)?;
            let (d, ta) = if pre {
                perk_taken(store, w, who, d, true, &mut rs, eval, typed)?
            } else {
                (d, None)
            };
            both_sides(w, &mut rs, da, ta)?;
            let d = &d;
            let r = resistance(store, w, who, &rule.resist, Some(t), &mut rs, used)?;
            let loss = if ap && r > 0.0 {
                if !sw.player_factor_two {
                    return Err(PLAYER_SHOT.into());
                }
                let (half, _) = rule.formula.loss(*d / 2.0, r)?;
                rs.push(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO);
                2.0 * half
            } else {
                rule.formula.loss(*d, r)?.0
            };
            rs.push(rules::DAMAGE_TYPED_FORMULA);
            let loss = if pre {
                loss
            } else {
                perk_taken(store, w, who, loss, false, &mut rs, eval, None)?.0
            };
            Ok(Calc {
                d: *d,
                r,
                loss,
                rules: rs,
            })
        }
    }
}

/// A physical hit of D `d`: the perks' entry points, the resistance and the
/// loss.
#[allow(clippy::too_many_arguments)]
fn physical(
    store: &Store,
    w: &mut World,
    attacker: ObjId,
    who: &Holder,
    d: f64,
    ap: bool,
    tp: bool,
    mut rs: Vec<&'static str>,
    used: &mut Used,
    eval: &mut Eval<'_>,
) -> Result<Calc, String> {
    let av = w
        .damage
        .sw
        .resist
        .clone()
        .ok_or("no resistance actor value named")?;
    let pre = w.perks.sw.damage_taken_pre;
    let d0 = d;
    let (d, da) = perk_dealt(store, w, attacker, d, &mut rs, eval, dealt_outside(ap, tp))?;
    // PK1: the target's entries on D before the resistance too.
    let (d, ta) = if pre {
        perk_taken(store, w, who, d, true, &mut rs, eval, taken_outside(tp))?
    } else {
        (d, None)
    };
    both_sides(w, &mut rs, da, ta)?;
    let r = resistance(store, w, who, &av, None, &mut rs, used)?;
    if da.is_some() || ta.is_some() {
        pk1_hit(w, &mut rs, ap, d0, r)?;
    }
    let loss = physical_loss(w, ap, tp, d0, d, r, &mut rs)?;
    let loss = if pre {
        loss
    } else {
        perk_taken(store, w, who, loss, false, &mut rs, eval, None)?.0
    };
    Ok(Calc {
        d,
        r,
        loss,
        rules: rs,
    })
}

/// A hit of `attacker` on `target` under the model: the loss computed,
/// taken off the target's health (`rules::DAMAGE_HIT_HEALTH`), the named
/// limb conditions left open, the death decided under
/// `rules::DAMAGE_DEATH_AT_ZERO`, and, when `events` and the model's
/// events are on, `OnHit` and the death's events raised. The line says the
/// loss and the rules it rests on.
pub fn attack(
    vm: &mut Vm<'_>,
    store: &Store,
    attacker: ObjId,
    target: ObjId,
    kind: &Kind,
    events: bool,
    b: &Budget,
) -> Result<Raised, E> {
    let max = store.limits.max_memory;
    let t = vm.world.now[crate::world::Clock::Real as usize];
    let label = |vm: &Vm<'_>, o: ObjId| vm.world.objects[o].label.clone();
    let head = format!(
        "{} hits {} ({})",
        label(vm, attacker),
        label(vm, target),
        kind.text()
    );
    let mut used = Used::new();
    let mut runs = Vec::new();
    let line = if vm.world.damage.dead.contains_key(&target) {
        vm.world
            .damage
            .count("hits\ton an actor the model has dead: no loss");
        format!("{head}: the model has the target dead; no loss")
    } else {
        let who = holder(&vm.world, target).ok_or("the target is not a placed actor")?;
        let hk = vm
            .world
            .runstate
            .avs
            .roles
            .get(&Role::Health)
            .cloned()
            .ok_or("the health actor value is not named (--actor-value-role health)")?;
        let calc = {
            let Vm { host, world, .. } = &mut *vm;
            let mut eval = |w: &mut World,
                            h: &Holder,
                            l: &[fo4_plugin::condition::Condition],
                            p: usize,
                            f: &str,
                            u: &mut Used| {
                host.conditions(w, h, l, p, f, u)
                    .unwrap_or_else(|| crate::effects::no_facts(w, h, l, p, f, u))
            };
            compute(
                store, world, attacker, target, &who, kind, &mut used, &mut eval,
            )
        };
        let held = vm.world.preset.holds(rules::DAMAGE_HIT_HEALTH);
        let avs = &mut vm.world.runstate.avs;
        let (text, health) = match &calc {
            // The measured preset holds the loss's taking off the health
            // (`damage_hit_health_damage_v1`, pending): the health is open.
            Ok(c) if held => {
                avs.open(&who, &hk);
                (
                    format!(
                        "D {} at resistance {}: loss {:.6} ({}); not taken off the health: the measured preset holds {}",
                        c.d,
                        c.r,
                        c.loss,
                        c.rules.join(", "),
                        rules::DAMAGE_HIT_HEALTH
                    ),
                    Err(crate::preset::HELD),
                )
            }
            Ok(c) => {
                avs.damage(&who, &hk, c.loss as f32);
                used.insert(rules::DAMAGE_HIT_HEALTH);
                for r in &c.rules {
                    used.insert(r);
                }
                (
                    format!(
                        "D {} at resistance {}: loss {:.6} ({})",
                        c.d,
                        c.r,
                        c.loss,
                        c.rules.join(", ")
                    ),
                    avs.value(store, max, &who, &hk, &mut used),
                )
            }
            Err(why) => {
                avs.open(&who, &hk);
                (
                    format!("loss undetermined: {why}"),
                    Err("a hit whose loss is not determined left the health open"),
                )
            }
        };
        for l in vm.world.damage.sw.limbs.clone() {
            vm.world
                .runstate
                .avs
                .open(&who, &crate::bind::record_key(&l));
            vm.world.damage.count(
                "hits\ta limb condition left open: where a hit lands and what it does to the limbs is not read",
            );
        }
        vm.world.damage.count(match &calc {
            Ok(c) if c.rules.contains(&rules::DAMAGE_PHYSICAL_E2) => {
                "hits\tloss by E2 (measured)".to_string()
            }
            Ok(c) if c.rules.iter().all(|r| crate::preset::supported(r)) => {
                "hits\tloss by DM1 (measured)".to_string()
            }
            Ok(_) => "hits\tloss by pending rules".to_string(),
            Err(why) => format!("hits\tloss undetermined: {why}"),
        });
        let mut died = false;
        let state = match health {
            Ok(h) => {
                if h <= 0.0 && vm.world.damage.sw.death_at_zero {
                    died = settle_zero(vm, store, target, Some(attacker), true, &mut used);
                }
                format!("health {h:.6}")
            }
            Err(why) => {
                if vm.world.damage.sw.death_at_zero {
                    vm.world.damage.open.insert(target, "its health is open");
                }
                format!("health open: {why}")
            }
        };
        if events && vm.world.damage.sw.events {
            // `OnHit` is the pending `rules::DAMAGE_MODEL_EVENTS`: the
            // measured preset holds it.
            if vm.world.preset.holds(rules::DAMAGE_MODEL_EVENTS) {
                vm.world
                    .damage
                    .count("hits	OnHit not raised: the measured preset holds it");
            } else {
                used.insert(rules::DAMAGE_MODEL_EVENTS);
                runs.extend(fight::hit(vm, store, target, attacker, b)?.runs);
            }
            // The death settle_zero queued is delivered here, after OnHit:
            // DM1's one OnDying, then one OnDeath.
            for (o, killer) in std::mem::take(&mut vm.world.damage.deaths) {
                used.insert(rules::DAMAGE_DEATH_EVENTS_DM1);
                runs.extend(fight::death_by(vm, store, o, killer, b)?.runs);
            }
        }
        format!(
            "{head}: {text}; {state}{}",
            if died { "; dies" } else { "" }
        )
    };
    vm.world.damage.lines.push((t, line.clone()));
    vm.rules.extend(used);
    Ok(Raised {
        t,
        what: line,
        runs,
    })
}
