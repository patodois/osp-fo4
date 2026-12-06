//! The damage model (`spec/damage.md`): a hit's health loss from its damage
//! and the target's resistance, health as damage on the actor-value store,
//! death, `IsDead`, condition 46 and `Kill`, with the actor-value store
//! (`crate::avstore`) and the inventory model (`crate::invstore`) on.
//!
//! Off by default (`quest_run --damage-model`). What is measured and what
//! is not:
//!
//! - **Measured** (E2, `rules::DAMAGE_PHYSICAL_E2`, conditional on its
//!   one-hit reading): an actor's ordinary hit of physical damage on the
//!   player loses `D·(0.15·D/R)^0.365` of the player's health, D the loss at
//!   resistance 0 (6.6 in E2) and R the player's damage resistance, at R 0
//!   and 10 to 100 ([`Formula::E2`], [`within_e2`]).
//! - **Pending**, each behind its own switch: the loss as damage on the
//!   health actor value (`rules::DAMAGE_HIT_HEALTH`, with the model), the
//!   formula outside E2's conditions and its bounds
//!   (`rules::DAMAGE_PHYSICAL_OUTSIDE_E2`, `rules::DAMAGE_REDUCTION_BOUNDS`),
//!   other damage types with the caller's settings
//!   (`rules::DAMAGE_TYPED_FORMULA`), worn armour added to the resistance
//!   (`rules::DAMAGE_ARMOUR_SUM`), death at 0 health
//!   (`rules::DAMAGE_DEATH_AT_ZERO`), `Kill` (`rules::DAMAGE_KILL_NATIVE`),
//!   the living state at the start (`rules::DAMAGE_ALIVE_AT_START`) and the
//!   fight events the model raises (`rules::DAMAGE_MODEL_EVENTS`).
//! - **Undetermined** (the reason named): the damage a weapon record gives
//!   a hit (E2 lost 6.6 at resistance 0 from a weapon whose record stores
//!   8), a damage type the caller does not name (radiation among them),
//!   critical hits (never assumed), where a hit lands and what it does to
//!   the limb conditions (each named limb condition is left open by a hit),
//!   essential and protected actors (not read: an actor an alias holds is
//!   left open at 0 health), and `Resurrect`.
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
}

pub(crate) const FLAGS: [(&str, &str); 6] = [
    ("--damage-outside-e2", "physical damage outside E2's conditions follows E2's formula and settings, the reduction held to 0.05 and 0.99 (pending)"),
    ("--damage-armour", "the worn armours' ratings, or their amounts of the damage type, add to the resistance actor value (pending)"),
    ("--damage-death-at-zero", "an actor whose health reaches 0 or less dies; one an alias holds is left open (pending)"),
    ("--damage-kill-native", "Actor.Kill makes its receiver dead, the argument the killer (pending)"),
    ("--damage-alive-at-start", "the player and the placed actors without record flag 0x200 are alive at the start; the flag's actors are open (pending)"),
    ("--damage-events", "a hit the model computes raises OnHit, a death it decides OnDying then OnDeath (pending)"),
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
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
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
        ]) {
            if on {
                out.push(format!("switch: {what} ({s})"));
            }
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
}

impl Kind {
    fn text(&self) -> String {
        match self {
            Kind::Unknown => "no damage given".into(),
            Kind::Physical(d) => format!("physical D {d}"),
            Kind::Typed(_, d) => format!("typed D {d}"),
            Kind::Weapon(_) => "a weapon record".into(),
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
            w.damage.using(rules::DAMAGE_KILL_NATIVE);
            if let std::collections::btree_map::Entry::Vacant(e) = w.damage.dead.entry(o) {
                e.insert(rules::DAMAGE_KILL_NATIVE);
                w.damage.open.remove(&o);
                w.damage.count("Kill: the actor is dead");
                if w.damage.sw.events {
                    w.damage.deaths.push((o, killer));
                }
            } else {
                w.damage.count("Kill on an actor the model has dead");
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

/// Decides the death of an actor at 0 health or less
/// (`rules::DAMAGE_DEATH_AT_ZERO`): dead, or open when an alias holds it.
fn settle_zero(
    vm: &mut Vm<'_>,
    store: &Store,
    o: ObjId,
    killer: Option<ObjId>,
    used: &mut Used,
) -> bool {
    if vm.world.player != Some(o) {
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
    }
    used.insert(rules::DAMAGE_DEATH_AT_ZERO);
    vm.world.damage.dead.insert(o, rules::DAMAGE_DEATH_AT_ZERO);
    vm.world.damage.open.remove(&o);
    vm.world.damage.count("deaths\tat 0 health");
    if vm.world.damage.sw.events {
        vm.world.damage.deaths.push((o, killer));
    }
    true
}

/// Whether the model has work for the step after a job.
pub fn waiting(w: &World) -> bool {
    !w.damage.zero.is_empty() || !w.damage.deaths.is_empty()
}

/// Settles the deaths a script's value change brought and delivers the
/// model's deaths' events (`rules::DAMAGE_MODEL_EVENTS`).
pub fn deliver(vm: &mut Vm<'_>, store: &Store, b: &Budget) -> Result<Vec<Raised>, E> {
    let mut used = Used::new();
    for (o, killer) in std::mem::take(&mut vm.world.damage.zero) {
        if !vm.world.damage.dead.contains_key(&o) {
            settle_zero(vm, store, o, killer, &mut used);
        }
    }
    let mut out = Vec::new();
    for (o, killer) in std::mem::take(&mut vm.world.damage.deaths) {
        used.insert(rules::DAMAGE_MODEL_EVENTS);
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
    if !w.damage.sw.armour {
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
    rules_out.push(rules::DAMAGE_ARMOUR_SUM);
    Ok(sum)
}

/// The attacker's damage-dealt entry point on `d` (`crate::perks`): `d`
/// unchanged with the perk model off.
fn perk_dealt(
    store: &Store,
    w: &mut World,
    attacker: ObjId,
    d: f64,
    rs: &mut Vec<&'static str>,
    eval: &mut Eval<'_>,
) -> Result<f64, String> {
    if !w.perks.sw.on {
        return Ok(d);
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
        rs.extend(got.rules);
    }
    Ok(got.value)
}

/// The target's damage-taken entry point on the loss.
fn perk_taken(
    store: &Store,
    w: &mut World,
    who: &Holder,
    loss: f64,
    rs: &mut Vec<&'static str>,
    eval: &mut Eval<'_>,
) -> Result<f64, String> {
    if !w.perks.sw.on {
        return Ok(loss);
    }
    let site = (
        w.perks.sw.damage_taken,
        rules::PERK_DAMAGE_TAKEN,
        "--perk-damage-taken",
    );
    let max = store.limits.max_memory;
    let got = crate::perks::apply_point(
        store,
        max,
        w,
        crate::perks::Role::DamageTaken,
        who,
        loss,
        site,
        eval,
    )?;
    if got.entries > 0 {
        rs.extend(got.rules);
    }
    Ok(got.value)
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
    let max = store.limits.max_memory;
    let sw = w.damage.sw.clone();
    let mut rs = Vec::new();
    match kind {
        Kind::Unknown => Err(
            "the caller's hit gives no damage (--assume-hit): the loss is not determined".into(),
        ),
        Kind::Weapon(k) => {
            let b = Budget::new(max);
            let (r, p) = store
                .raw_with_plugin(k, &b)
                .ok()
                .flatten()
                .ok_or("the weapon's record could not be read")?;
            let wpn = rec::Weapon::decode(&r, store.order(), p, &b)
                .map_err(|_| "the weapon's record could not be read")?;
            Err(if wpn.templated {
                "a weapon with an object template: its instance's damage is not read"
            } else if !wpn.typed.is_empty() {
                "a weapon with typed damage (DAMA): how its record's damage becomes a hit's is not established"
            } else {
                "how a weapon record's base damage becomes a hit's D is not established (E2 lost 6.6 at resistance 0 from a weapon whose record stores 8)"
            }
            .into())
        }
        Kind::Physical(d) => {
            let av = sw.resist.clone().ok_or("no resistance actor value named")?;
            let d = &perk_dealt(store, w, attacker, *d, &mut rs, eval)?;
            let r = resistance(store, w, who, &av, None, &mut rs, used)?;
            let ap = w.player == Some(attacker);
            let tp = w.player == Some(target);
            let (loss, bound) = Formula::E2.loss(*d, r)?;
            match within_e2(ap, tp, *d, r) {
                Ok(()) => rs.push(rules::DAMAGE_PHYSICAL_E2),
                Err(why) => {
                    if !sw.outside_e2 {
                        return Err(why.into());
                    }
                    rs.push(rules::DAMAGE_PHYSICAL_OUTSIDE_E2);
                    if bound {
                        rs.push(rules::DAMAGE_REDUCTION_BOUNDS);
                    }
                }
            }
            let loss = perk_taken(store, w, who, loss, &mut rs, eval)?;
            Ok(Calc {
                d: *d,
                r,
                loss,
                rules: rs,
            })
        }
        Kind::Typed(t, d) => {
            let rule = sw
                .types
                .iter()
                .find(|x| x.damage_type == *t)
                .cloned()
                .ok_or("a damage type the caller does not name (--damage-type): its resistance and settings are not read")?;
            let d = &perk_dealt(store, w, attacker, *d, &mut rs, eval)?;
            let r = resistance(store, w, who, &rule.resist, Some(t), &mut rs, used)?;
            let (loss, _) = rule.formula.loss(*d, r)?;
            rs.push(rules::DAMAGE_TYPED_FORMULA);
            let loss = perk_taken(store, w, who, loss, &mut rs, eval)?;
            Ok(Calc {
                d: *d,
                r,
                loss,
                rules: rs,
            })
        }
    }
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
            Ok(_) => "hits\tloss by pending rules".to_string(),
            Err(why) => format!("hits\tloss undetermined: {why}"),
        });
        let mut died = false;
        let state = match health {
            Ok(h) => {
                if h <= 0.0 && vm.world.damage.sw.death_at_zero {
                    died = settle_zero(vm, store, target, Some(attacker), &mut used);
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
            used.insert(rules::DAMAGE_MODEL_EVENTS);
            runs.extend(fight::hit(vm, store, target, attacker, b)?.runs);
            // The death settle_zero queued is delivered here, after OnHit.
            for (o, killer) in std::mem::take(&mut vm.world.damage.deaths) {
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
