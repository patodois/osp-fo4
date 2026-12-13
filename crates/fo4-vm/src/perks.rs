//! The perk model (`spec/perks.md`): the perks an actor holds (its base's
//! `PRKR` and the run's `AddPerk` and `RemovePerk`), their abilities
//! through the effect model (`crate::effects`), and their entry points
//! applied to the numbers the engine already models: a hit's damage dealt
//! and taken (`crate::damage`), the XP a reward gives (`crate::avstore`),
//! and a consumed ingestible's magnitude and duration (`crate::effects`).
//!
//! Off by default (`quest_run --perks`, with `--actor-values` and
//! `--perks-base`). Nothing about perks is measured. What the records give
//! (read by `fo4_plugin::perks`, cited there): a perk's entries with their
//! type, rank byte, priority, entry point, function code, condition tabs and
//! data. Every use of them is a pending rule behind its own switch, or a
//! caller assumption:
//!
//! - which entry point index is what (damage dealt, XP and the others of
//!   [`ROLES`]) is the caller's (`--perk-entry-point ROLE N`,
//!   `--perk-entry-points-unnamed-other`): no public source gives Fallout
//!   4's entry points;
//! - what each function code does to the number (`--perk-fn-set`,
//!   `--perk-fn-add`, `--perk-fn-multiply`, `--perk-fn-add-av-mult`,
//!   `--perk-fn-set-av-mult`, `--perk-fn-multiply-av-mult`,
//!   `--perk-fn-multiply-one-plus-av-mult`);
//! - the order of several entries on one entry point when their functions
//!   do not commute (`--perk-entry-order-priority`); entries of one kind
//!   (all adding, or all multiplying) need no order;
//! - an entry's rank byte (`--perk-entry-rank`), a condition tab run on 0
//!   read on the perk's holder (`--perk-tab-owner`); other tabs stay
//!   undetermined;
//! - where an entry point enters each number (`--perk-damage-dealt`,
//!   `--perk-damage-taken`, `--perk-xp-gain`, `--perk-effect-magnitude`,
//!   `--perk-effect-duration`);
//! - a held perk's ability spells applied while it is held
//!   (`--perk-abilities`, with `--effects`), archetype 34 entries among them
//!   read as archetype 0 (`--perk-ability-archetype-34`);
//! - the run's `AddPerk`, `RemovePerk` and `HasPerk` on actors other than
//!   the player (`--perk-run-actors`);
//! - a perk's requirements (its `DATA` level, its own conditions, the perk
//!   whose `NNAM` names it) read as conditions (`--perk-requirements`):
//!   reported, never enforced.
//!
//! Without a rule the number is left open with the reason. Not modelled:
//! quest stage entries, entry points of barter, locks, hacking, VATS,
//! crafting, dialogue and the rest (counted by `perk_census`), the
//! abilities of placed actors' listed perks, ability conditions evaluated
//! again later, and perk fragments.
use crate::{
    avstore::{Holder, Used},
    bind,
    cond::Truth,
    data::key_record,
    effects::{self, Eval, How},
    host::{NativeCall, Reply},
    rules,
    world::{Clock, Val, World},
};
use fo4_core::Budget;
use fo4_plugin::{
    effects as fx,
    perks::{self as rec, data_type, kind, Entry, Perk},
    typed::Store,
    FormKey, Record,
};
use std::collections::{BTreeMap, BTreeSet};

/// What an entry point is for, as the caller names it (a caller
/// assumption: no public source gives Fallout 4's entry point indexes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    DamageDealt,
    DamageTaken,
    CarryWeight,
    Xp,
    ItemWeight,
    EffectMagnitude,
    EffectDuration,
    Barter,
    Lock,
    Hacking,
    Vats,
    Crafting,
    Dialogue,
    Other,
}

/// The roles a caller may name, by their words.
pub const ROLES: [(&str, Role); 14] = [
    ("damage-dealt", Role::DamageDealt),
    ("damage-taken", Role::DamageTaken),
    ("carry-weight", Role::CarryWeight),
    ("xp", Role::Xp),
    ("item-weight", Role::ItemWeight),
    ("effect-magnitude", Role::EffectMagnitude),
    ("effect-duration", Role::EffectDuration),
    ("barter", Role::Barter),
    ("lock", Role::Lock),
    ("hacking", Role::Hacking),
    ("vats", Role::Vats),
    ("crafting", Role::Crafting),
    ("dialogue", Role::Dialogue),
    ("other", Role::Other),
];

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        ROLES.iter().find(|(w, _)| *w == s).map(|(_, r)| *r)
    }
    pub fn word(self) -> &'static str {
        ROLES
            .iter()
            .find(|(_, r)| *r == self)
            .map_or("?", |(w, _)| w)
    }
    /// The model of the engine the role's numbers belong to.
    pub fn model(self) -> &'static str {
        match self {
            Role::DamageDealt | Role::DamageTaken => "damage",
            Role::CarryWeight => "actor values: carry weight (no site)",
            Role::Xp => "actor values: XP",
            Role::ItemWeight => "items: weight (no site)",
            Role::EffectMagnitude | Role::EffectDuration => "effects",
            Role::Barter => "barter (not modelled)",
            Role::Lock => "locks (not modelled)",
            Role::Hacking => "hacking (not modelled)",
            Role::Vats => "VATS (not modelled)",
            Role::Crafting => "crafting (not modelled)",
            Role::Dialogue => "dialogue (not modelled)",
            Role::Other => "other (not modelled)",
        }
    }
}

/// The model an entry point touches for a census: by the caller's role
/// where named, else by what its entries' `EPFD` words name;
/// `point_lines` are the census's per-point counts (`"N\tEPFD names\tSIG"`,
/// `"N\tEPFT\tCODE"`).
pub fn model_of_point(
    n: u8,
    point_lines: &BTreeMap<String, u64>,
    roles: &BTreeMap<u8, Role>,
) -> (&'static str, &'static str) {
    if let Some(r) = roles.get(&n) {
        return (r.model(), "the caller's role");
    }
    let has = |what: &str| point_lines.contains_key(&format!("{n}\tEPFD names\t{what}"));
    if has("LVLI") {
        ("items: a leveled list", "the data: EPFD names a LVLI")
    } else if has("SPEL") {
        ("effects: a spell", "the data: EPFD names a SPEL")
    } else if point_lines.contains_key(&format!("{n}\tEPFT\t4")) {
        (
            "activation choices (not modelled)",
            "the data: EPFT 4, no data, a label",
        )
    } else {
        ("not decided", "neither the data nor the caller")
    }
}

/// The function codes the model reads, each under its rule and switch:
/// (code, switch, rule, what it does).
pub const FUNCTIONS: [(u8, &str, &str, &str); 7] = [
    (
        1,
        "--perk-fn-set",
        rules::PERK_FN_SET,
        "sets the number to the entry's float",
    ),
    (
        2,
        "--perk-fn-add",
        rules::PERK_FN_ADD,
        "adds the entry's float",
    ),
    (
        3,
        "--perk-fn-multiply",
        rules::PERK_FN_MULTIPLY,
        "multiplies by the entry's float",
    ),
    (
        5,
        "--perk-fn-add-av-mult",
        rules::PERK_FN_ADD_AV_MULT,
        "adds the holder's actor value times the entry's float",
    ),
    (
        12,
        "--perk-fn-set-av-mult",
        rules::PERK_FN_SET_AV_MULT,
        "sets the number to the holder's actor value times the entry's float",
    ),
    (
        13,
        "--perk-fn-multiply-av-mult",
        rules::PERK_FN_MULTIPLY_AV_MULT,
        "multiplies by the holder's actor value times the entry's float",
    ),
    (
        14,
        "--perk-fn-multiply-one-plus-av-mult",
        rules::PERK_FN_MULTIPLY_ONE_PLUS_AV_MULT,
        "multiplies by 1 plus the holder's actor value times the entry's float",
    ),
];

/// Which functions commute with each other: adding (2, 5) and multiplying
/// (3, 13, 14); setting (1, 12) commutes with nothing.
fn class(function: u8) -> Option<u8> {
    match function {
        2 | 5 => Some(0),
        3 | 13 | 14 => Some(1),
        _ => None,
    }
}

/// Why an order of entries whose functions do not commute lies outside
/// what PK1 read (`rules::PERK_ORDER_OUTSIDE_PK1`): PK1 read one set
/// (function 1) with multiplies (function 3) at other priorities. `prios`
/// are the applied entries' (priority, function).
pub fn order_outside_pk1(prios: &[(u8, u8)]) -> Option<&'static str> {
    if prios.iter().any(|(_, f)| *f != 1 && *f != 3) {
        return Some("a mix with a function other than a set (1) and a multiply (3)");
    }
    let sets: Vec<u8> = prios.iter().filter(|x| x.1 == 1).map(|x| x.0).collect();
    if sets.len() > 1 {
        return Some("two or more sets on one entry point");
    }
    if sets
        .first()
        .is_some_and(|p| prios.iter().any(|x| x.1 == 3 && x.0 == *p))
    {
        return Some("a set and a multiply at one priority (PK1 did not separate a tie)");
    }
    None
}

/// The model's switches, each off by default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Switches {
    /// `--perks`.
    pub on: bool,
    /// `--perk-entry-point ROLE N` (repeated), the caller's.
    pub points: BTreeMap<u8, Role>,
    /// `--perk-entry-points-unnamed-other`, the caller's.
    pub unnamed_other: bool,
    /// The function codes whose switch is on.
    pub functions: BTreeSet<u8>,
    /// `--perk-entry-order-priority` (refuted by PK1, kept for old runs).
    pub order_priority: bool,
    /// `--perk-entry-order-descending` (PK1).
    pub order_descending: bool,
    /// `--perk-entry-rank`.
    pub entry_rank: bool,
    /// `--perk-tab-owner`.
    pub tab_owner: bool,
    /// `--perk-abilities`.
    pub abilities: bool,
    /// `--perk-ability-archetype-34`.
    pub archetype_34: bool,
    /// `--perk-run-actors`.
    pub run_actors: bool,
    /// `--perk-requirements`.
    pub requirements: bool,
    /// `--perk-damage-dealt`.
    pub damage_dealt: bool,
    /// `--perk-damage-taken` (refuted by PK1, kept for old runs).
    pub damage_taken: bool,
    /// `--perk-damage-taken-pre` (PK1).
    pub damage_taken_pre: bool,
    /// `--perk-xp-gain` (refuted by PK1, kept for old runs).
    pub xp_gain: bool,
    /// `--perk-xp-gain-not-direct` (PK1).
    pub xp_not_direct: bool,
    /// `--perk-effect-magnitude`.
    pub effect_magnitude: bool,
    /// `--perk-effect-duration`.
    pub effect_duration: bool,
    /// `--set-perk HOLDER|player PERK` (repeated): perks the caller gives at
    /// the start, by (holder key, perk key) (a situation's `perk`).
    pub set: Vec<(String, String)>,
}

const FLAGS: [(&str, &str); 17] = [
    ("--perk-entry-points-unnamed-other", "every entry point the caller does not name is on none of the modelled numbers (the caller's assumption; PK1)"),
    ("--perk-entry-order-priority", "entries on one entry point whose functions do not commute apply in ascending PRKE priority, then by perk and entry (refuted by PK1; kept for old runs)"),
    ("--perk-entry-order-descending", "entries on one entry point whose functions do not commute apply in descending PRKE priority, the lowest last (PK1, for one set with multiplies at other priorities; any other mix pending)"),
    ("--perk-entry-rank", "an entry of a ranked perk applies only while the holder's rank in the perk equals its PRKE rank byte, ranks counted from 0, the first rank's entries included (PK1, CF6)"),
    ("--perk-tab-owner", "an entry point's condition tab run on 0 is evaluated on the perk's holder (pending)"),
    ("--perk-abilities", "a held perk's ability spells apply their entries on the modifier layer while the perk is held (PK1)"),
    ("--perk-ability-archetype-34", "an ability's archetype 34 entry naming an actor value is read as archetype 0 (PK1)"),
    ("--perk-run-actors", "AddPerk, RemovePerk and HasPerk on actors other than the player follow the run's changes (PK1)"),
    ("--perk-requirements", "a perk's DATA level, its own conditions and the perk whose NNAM names it are its requirements, reported as conditions and never enforced (PK1)"),
    ("--perk-damage-dealt", "the attacker's damage-dealt entry point changes a hit's D before the resistance (PK1; outside its hits pending)"),
    ("--perk-damage-taken", "the target's damage-taken entry point changes a hit's loss after the resistance (refuted by PK1; kept for old runs)"),
    ("--perk-damage-taken-pre", "the target's damage-taken entry point changes a hit's D before the resistance (PK1, the player hit by an actor; outside its hits pending)"),
    ("--perk-xp-gain", "the player's XP entry point changes a reward's gain after AV1's formula, direct or not (refuted by PK1; kept for old runs)"),
    ("--perk-xp-gain-not-direct", "the player's XP entry point multiplies a reward that is not direct after AV1's formula; a direct reward takes no perk (PK1)"),
    ("--perk-effect-magnitude", "the consumer's effect-magnitude entry point changes each consumed entry's magnitude (pending)"),
    ("--perk-effect-duration", "the consumer's effect-duration entry point changes each consumed entry's duration (pending)"),
    ("--perk-fn-*", "the function codes switched on below"),
];

impl Switches {
    /// Takes the switches out of `a`.
    pub fn take(a: &mut Vec<String>) -> Result<Self, &'static str> {
        let mut s = Self::default();
        let mut flag = |name: &str| {
            let on = a.iter().any(|x| x == name);
            a.retain(|x| x != name);
            on
        };
        s.on = flag("--perks");
        s.unnamed_other = flag("--perk-entry-points-unnamed-other");
        s.order_priority = flag("--perk-entry-order-priority");
        s.order_descending = flag("--perk-entry-order-descending");
        s.entry_rank = flag("--perk-entry-rank");
        s.tab_owner = flag("--perk-tab-owner");
        s.abilities = flag("--perk-abilities");
        s.archetype_34 = flag("--perk-ability-archetype-34");
        s.run_actors = flag("--perk-run-actors");
        s.requirements = flag("--perk-requirements");
        s.damage_dealt = flag("--perk-damage-dealt");
        s.damage_taken = flag("--perk-damage-taken");
        s.damage_taken_pre = flag("--perk-damage-taken-pre");
        s.xp_gain = flag("--perk-xp-gain");
        s.xp_not_direct = flag("--perk-xp-gain-not-direct");
        s.effect_magnitude = flag("--perk-effect-magnitude");
        s.effect_duration = flag("--perk-effect-duration");
        for (code, name, _, _) in FUNCTIONS {
            if flag(name) {
                s.functions.insert(code);
            }
        }
        while let Some(i) = a.iter().position(|x| x == "--perk-entry-point") {
            let usage = "--perk-entry-point ROLE N (ROLE one of damage-dealt, damage-taken, carry-weight, xp, item-weight, effect-magnitude, effect-duration, barter, lock, hacking, vats, crafting, dialogue, other; N 0 to 255)";
            let r = a.get(i + 1).and_then(|x| Role::parse(x)).ok_or(usage)?;
            let n = a
                .get(i + 2)
                .and_then(|x| x.parse::<u8>().ok())
                .ok_or(usage)?;
            s.points.insert(n, r);
            a.drain(i..i + 3);
        }
        while let Some(i) = a.iter().position(|x| x == "--set-perk") {
            let usage = "--set-perk HOLDER|player PERK (each PLUGIN:OBJECTID)";
            let h = a.get(i + 1).and_then(|x| Holder::of_key(x)).ok_or(usage)?;
            let p = a
                .get(i + 2)
                .and_then(|x| key_record(x).or_else(|| crate::player::parse_key(x)))
                .ok_or(usage)?;
            s.set.push((h.key(), bind::record_key(&p)));
            a.drain(i..i + 3);
        }
        if !s.on && s != Self::default() {
            return Err("the perk model's switches need --perks");
        }
        if s.archetype_34 && !s.abilities {
            return Err("--perk-ability-archetype-34 needs --perk-abilities");
        }
        if s.order_priority && s.order_descending {
            return Err(
                "--perk-entry-order-priority (refuted) and --perk-entry-order-descending: give one",
            );
        }
        if s.damage_taken && s.damage_taken_pre {
            return Err("--perk-damage-taken (refuted) and --perk-damage-taken-pre: give one");
        }
        if s.xp_gain && s.xp_not_direct {
            return Err("--perk-xp-gain (refuted) and --perk-xp-gain-not-direct: give one");
        }
        Ok(s)
    }
    /// The number of command-line words the switches took.
    pub fn words(&self) -> usize {
        [
            self.on,
            self.unnamed_other,
            self.order_priority,
            self.order_descending,
            self.entry_rank,
            self.tab_owner,
            self.abilities,
            self.archetype_34,
            self.run_actors,
            self.requirements,
            self.damage_dealt,
            self.damage_taken,
            self.damage_taken_pre,
            self.xp_gain,
            self.xp_not_direct,
            self.effect_magnitude,
            self.effect_duration,
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
            + self.functions.len()
            + 3 * self.points.len()
            + 3 * self.set.len()
    }
    /// The census lines of the switches on.
    pub fn census_lines(&self) -> Vec<String> {
        if !self.on {
            return Vec::new();
        }
        let mut out = vec![
            "switch: the perk model: the perks a holder's base lists and the run's AddPerk and RemovePerk, their entries read from the records (PK1; --perks)".to_string(),
        ];
        for ((s, what), on) in FLAGS.iter().zip([
            self.unnamed_other,
            self.order_priority,
            self.order_descending,
            self.entry_rank,
            self.tab_owner,
            self.abilities,
            self.archetype_34,
            self.run_actors,
            self.requirements,
            self.damage_dealt,
            self.damage_taken,
            self.damage_taken_pre,
            self.xp_gain,
            self.xp_not_direct,
            self.effect_magnitude,
            self.effect_duration,
            false,
        ]) {
            if on {
                out.push(format!("switch: {what} ({s})"));
            }
        }
        for (code, name, rule, what) in FUNCTIONS {
            if self.functions.contains(&code) {
                let st = if crate::preset::supported(rule) {
                    "PK1"
                } else {
                    "pending"
                };
                out.push(format!(
                    "switch: function code {code} {what} ({st}; {name})"
                ));
            }
        }
        if !self.points.is_empty() {
            out.push(format!(
                "assumption from the command line: the caller names {} entry point(s) by role (--perk-entry-point)",
                self.points.len()
            ));
        }
        if !self.set.is_empty() {
            out.push(format!(
                "assumption from the command line: {} perk(s) given at the start (--set-perk)",
                self.set.len()
            ));
        }
        out
    }
}

/// The model's state (kept in [`World`]).
#[derive(Debug, Default)]
pub struct Perks {
    pub sw: Switches,
    /// The run's `AddPerk` (true) and `RemovePerk` (false) by (holder key,
    /// perk key), with the times `AddPerk` gave it.
    pub changes: BTreeMap<(String, String), (bool, u32)>,
    /// The perk naming each perk in its `NNAM`, read once when the
    /// requirements are first asked.
    prev: Option<BTreeMap<String, String>>,
    /// (real-time second, line), in order.
    pub lines: Vec<(f64, String)>,
    pub counts: BTreeMap<String, u64>,
    /// Rules relied on, taken by the host.
    pub used: Vec<&'static str>,
}

impl Perks {
    pub fn count(&mut self, k: impl Into<String>) {
        *self.counts.entry(k.into()).or_default() += 1;
    }
    fn using(&mut self, r: &'static str) {
        if !self.used.contains(&r) {
            self.used.push(r);
        }
    }
}

fn now(w: &World) -> f64 {
    w.now[Clock::Real as usize]
}

/// A perk record read.
pub fn read_perk(
    store: &Store,
    max: u64,
    k: &FormKey,
) -> Result<(Perk, Record, usize), &'static str> {
    let (r, p) = store
        .raw_with_plugin(k, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the perk names no winning record")?;
    if r.signature != *b"PERK" {
        return Err("the perk names no PERK");
    }
    let x = Perk::decode(&r, store.order(), p).map_err(|_| "the perk record could not be read")?;
    Ok((x, r, p))
}

/// The reason a templated base's perks give.
pub const TEMPLATED: &str =
    "a templated actor base: which template gives the perks is not established";

/// The perks `who` holds now with its rank in each (counted from 0; `None`
/// where not known): its base's `PRKR` (the rank byte), then the run's
/// changes.
pub fn held(
    store: &Store,
    max: u64,
    w: &World,
    who: &Holder,
) -> Result<BTreeMap<String, (FormKey, Option<u32>)>, &'static str> {
    let b = Budget::new(max);
    let base = match who {
        Holder::Player => w
            .player_base_object
            .clone()
            .ok_or("the player's base is not named (--player-base-object)")?,
        Holder::Ref(k) => {
            let key = bind::record_key(k);
            if !w.perks.sw.run_actors && w.runstate.actor_perks_changed.contains(&key) {
                return Err("the run changed the actor's perks (--perk-run-actors)");
            }
            bind::base_of(store, k, &b)
                .ok()
                .flatten()
                .ok_or("not a placed actor whose base can be read")?
        }
    };
    let (r, p) = store
        .raw_with_plugin(&base, &b)
        .ok()
        .flatten()
        .ok_or("the actor base could not be read")?;
    if r.signature != *b"NPC_" {
        return Err("the base is not an NPC_");
    }
    if r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
        return Err(TEMPLATED);
    }
    let mut out = BTreeMap::new();
    for (k, rank) in
        rec::base_perks(&r, store.order(), p).map_err(|_| "the base's PRKR could not be read")?
    {
        out.insert(bind::record_key(&k), (k, Some(u32::from(rank))));
    }
    let hk = who.key();
    if *who == Holder::Player {
        // The runstate's own record of the player's changes (kept under
        // `--perks-base` with or without this model).
        for (pk, add) in &w.runstate.player_perks {
            if !w.perks.changes.contains_key(&(hk.clone(), pk.clone())) {
                if *add {
                    if let Some(k) = key_record(pk) {
                        out.entry(pk.clone()).or_insert((k, None));
                    }
                } else {
                    out.remove(pk);
                }
            }
        }
    }
    for ((h, pk), (on, adds)) in &w.perks.changes {
        if *h != hk {
            continue;
        }
        if !*on {
            out.remove(pk);
            continue;
        }
        let Some(k) = key_record(pk) else { continue };
        let rank = match out.get(pk) {
            Some((_, Some(r))) => Some(r + adds),
            Some((_, None)) => None,
            None => adds.checked_sub(1),
        };
        out.insert(pk.clone(), (k, rank));
    }
    Ok(out)
}

/// What an entry point did to a number.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub value: f64,
    /// Entries applied.
    pub entries: usize,
    /// The function codes of the entries applied, in order.
    pub functions: Vec<u8>,
    pub rules: Vec<&'static str>,
    /// What was applied, as text.
    pub detail: String,
}

/// A candidate entry: (priority, perk key, entry index), its entry, its
/// record and plugin, the holder's rank.
type Cand = (
    (u8, String, usize),
    Entry,
    std::rc::Rc<Record>,
    usize,
    Option<u32>,
);

fn who_text(who: &Holder) -> String {
    match who {
        Holder::Player => "the player".into(),
        Holder::Ref(k) => bind::record_key(k),
    }
}

/// The holder's entries on `role`'s entry points applied to `base`: the
/// value, or why it is open. `site` is the switch and rule of where the
/// entry point enters this number; with it off, a holder with an entry
/// there leaves the number open. With the model off, `base` unchanged.
#[allow(clippy::too_many_arguments)]
pub fn entry_point(
    store: &Store,
    max: u64,
    w: &mut World,
    role: Role,
    owner: &Holder,
    base: f64,
    site: (bool, &'static str, &'static str),
    eval: &mut Eval<'_>,
) -> Result<Applied, String> {
    let mut out = Applied {
        value: base,
        entries: 0,
        functions: Vec::new(),
        rules: Vec::new(),
        detail: String::new(),
    };
    if !w.perks.sw.on {
        return Ok(out);
    }
    let sw = w.perks.sw.clone();
    out.rules.push(rules::PERK_MODEL);
    let held =
        held(store, max, w, owner).map_err(|e| format!("the holder's perks are not known: {e}"))?;
    let mut unnamed = BTreeSet::new();
    let mut cands: Vec<Cand> = Vec::new();
    for (pk, (fk, rank)) in &held {
        let (perk, r, p) = read_perk(store, max, fk).map_err(|e| format!("a held perk: {e}"))?;
        let r = std::rc::Rc::new(r);
        for (i, e) in perk.entries.iter().enumerate() {
            let Some((pt, _, _)) = e.point() else {
                continue;
            };
            match sw.points.get(&pt) {
                Some(x) if *x == role => {
                    cands.push(((e.priority, pk.clone(), i), e.clone(), r.clone(), p, *rank))
                }
                Some(_) => {}
                None if sw.unnamed_other => {}
                None => {
                    unnamed.insert(pt);
                }
            }
        }
    }
    if sw.unnamed_other {
        out.rules.push(rules::PERK_POINTS_CALLER);
    }
    if !unnamed.is_empty() {
        return Err(format!(
            "the holder's perks use entry point(s) {} the caller does not name: whether one is on {} is not established (--perk-entry-point)",
            unnamed.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "),
            role.word()
        ));
    }
    if cands.is_empty() {
        out.detail = format!("no entry of the holder's perks is on {}", role.word());
        return Ok(out);
    }
    out.rules.push(rules::PERK_POINTS_CALLER);
    if !site.0 {
        return Err(format!(
            "the holder has {} entr(y/ies) on {}: where the entry point enters this number is not established ({})",
            cands.len(),
            role.word(),
            site.2
        ));
    }
    out.rules.push(site.1);
    // Ranks and condition tabs. A perk with an entry for a rank above the
    // first on this number is a ranked one: its first rank's entries (byte
    // 0) obey the rank as well (CF6: only the current rank's entry applies).
    let ranked: BTreeSet<String> = cands
        .iter()
        .filter(|c| c.1.rank != 0)
        .map(|c| c.0 .1.clone())
        .collect();
    let mut applied: Vec<Cand> = Vec::new();
    for c in cands {
        let (_, e, r, p, rank) = &c;
        if e.rank != 0 || ranked.contains(&c.0 .1) {
            if !sw.entry_rank {
                return Err(
                    "an entry for a rank: at which rank of the holder it applies is not established (--perk-entry-rank)"
                        .into(),
                );
            }
            out.rules.push(rules::PERK_ENTRY_RANK);
            match rank {
                None => return Err("the holder's rank in the perk is not known".into()),
                Some(x) if *x != u32::from(e.rank) => continue,
                Some(_) => {}
            }
        }
        let mut skip = false;
        for t in &e.tabs {
            let list = rec::conditions_at(r, Some(t.first), &Budget::new(max))
                .map_err(|_| "a condition tab could not be read".to_string())?;
            if list.is_empty() {
                continue;
            }
            if t.run_on != 0 {
                return Err(format!(
                    "a condition tab run on {}: which party it names on this entry point is not established",
                    t.run_on
                ));
            }
            if !sw.tab_owner {
                return Err(
                    "a condition tab run on 0: whose conditions they are is not established (--perk-tab-owner)"
                        .into(),
                );
            }
            out.rules.push(rules::PERK_TAB_OWNER);
            let mut used = Used::new();
            let truth = eval(w, owner, &list, *p, &r.source.file, &mut used);
            for u in used {
                out.rules.push(u);
            }
            match truth {
                Truth::True => {}
                Truth::False => {
                    skip = true;
                    break;
                }
                Truth::Undetermined(why) => {
                    return Err(format!(
                        "an entry's conditions are undetermined: {}",
                        why.first()
                            .map_or("no reason given".to_string(), |x| format!(
                                "function {}: {}",
                                x.function, x.why
                            ))
                    ))
                }
            }
        }
        if !skip {
            applied.push(c);
        }
    }
    // The order.
    applied.sort_by(|a, b| a.0.cmp(&b.0));
    let fns: Vec<u8> = applied
        .iter()
        .filter_map(|c| c.1.point().map(|x| x.1))
        .collect();
    let one_class = fns
        .first()
        .and_then(|f| class(*f))
        .is_some_and(|k| fns.iter().all(|f| class(*f) == Some(k)));
    if applied.len() > 1 && !one_class {
        if sw.order_descending {
            // PK1: descending priority, the lowest last; ties by perk and
            // entry as before.
            applied.sort_by(|a, b| b.0 .0.cmp(&a.0 .0).then_with(|| a.0.cmp(&b.0)));
            out.rules.push(rules::PERK_ENTRY_ORDER_DESCENDING_PK1);
            let prios: Vec<(u8, u8)> = applied
                .iter()
                .filter_map(|c| c.1.point().map(|x| (c.0 .0, x.1)))
                .collect();
            if let Some(why) = order_outside_pk1(&prios) {
                if w.preset.holds(rules::PERK_ORDER_OUTSIDE_PK1) {
                    return Err(format!(
                        "{why}: PK1 read one set with multiplies at other priorities ({}): {}",
                        rules::PERK_ORDER_OUTSIDE_PK1,
                        crate::preset::HELD
                    ));
                }
                out.rules.push(rules::PERK_ORDER_OUTSIDE_PK1);
            }
        } else if sw.order_priority {
            out.rules.push(rules::PERK_ENTRY_ORDER_PRIORITY);
        } else {
            return Err(format!(
                "{} entries whose functions do not commute: their order is not established (--perk-entry-order-descending)",
                applied.len()
            ));
        }
    }
    let mut v = base;
    let mut parts = Vec::new();
    for ((prio, pk, i), e, r, p, _) in &applied {
        let (_, f, _) = e.point().expect("an entry point");
        let Some((_, switch, rule, _)) = FUNCTIONS.iter().find(|x| x.0 == f) else {
            return Err(format!("function code {f} is not modelled"));
        };
        if !sw.functions.contains(&f) {
            return Err(format!(
                "function code {f}: what it does to the number is not established ({switch})"
            ));
        }
        out.rules.push(rule);
        let x = match f {
            1..=3 => f64::from(
                e.float()
                    .ok_or("an entry whose data is not one float (EPFT 1)".to_string())?,
            ),
            _ => {
                if e.data_type != Some(data_type::FORM_FLOAT) {
                    return Err(
                        "an entry whose data is not an actor value and a float (EPFT 8)".into(),
                    );
                }
                let av = rec::data_form(r, e, store.order(), *p)
                    .ok()
                    .flatten()
                    .filter(|k| store.signature(k) == Some(*b"AVIF"))
                    .ok_or("an entry's data names no AVIF".to_string())?;
                let m = f64::from(e.second_float().ok_or("an entry's float is not read")?);
                let mut used = Used::new();
                let a = w
                    .runstate
                    .avs
                    .value(store, max, owner, &bind::record_key(&av), &mut used)
                    .map_err(|why| format!("the entry's actor value: {why}"))?;
                for u in used {
                    out.rules.push(u);
                }
                f64::from(a) * m
            }
        };
        if !x.is_finite() {
            return Err("an entry's number is not finite".into());
        }
        v = match f {
            1 | 12 => x,
            2 | 5 => v + x,
            3 | 13 => v * x,
            _ => v * (1.0 + x),
        };
        parts.push(format!(
            "{pk} entry {i} (priority {prio}) function {f}: {v}"
        ));
        out.entries += 1;
        out.functions.push(f);
    }
    out.value = v;
    out.detail = if parts.is_empty() {
        "every entry skipped by its rank or conditions".into()
    } else {
        parts.join("; ")
    };
    out.rules.sort();
    out.rules.dedup();
    Ok(out)
}

/// [`entry_point`] with its outcome counted and written as a line, and its
/// rules taken by the model.
#[allow(clippy::too_many_arguments)]
pub fn apply_point(
    store: &Store,
    max: u64,
    w: &mut World,
    role: Role,
    owner: &Holder,
    base: f64,
    site: (bool, &'static str, &'static str),
    eval: &mut Eval<'_>,
) -> Result<Applied, String> {
    if !w.perks.sw.on {
        return entry_point(store, max, w, role, owner, base, site, eval);
    }
    let got = entry_point(store, max, w, role, owner, base, site, eval);
    let t = now(w);
    match &got {
        Ok(a) => {
            for r in &a.rules {
                w.perks.using(r);
            }
            w.perks.count(format!(
                "entry points\t{}: {}",
                role.word(),
                if a.entries > 0 {
                    "applied"
                } else {
                    "no entry applies"
                }
            ));
            if a.entries > 0 {
                let line = format!(
                    "{}: {} {base} -> {} ({}; {})",
                    who_text(owner),
                    role.word(),
                    a.value,
                    a.detail,
                    a.rules.join(", ")
                );
                w.perks.lines.push((t, line));
            }
        }
        Err(why) => {
            w.perks.using(rules::PERK_MODEL);
            w.perks
                .count(format!("entry points\t{}: open: {why}", role.word()));
            w.perks.lines.push((
                t,
                format!("{}: {} {base} -> open: {why}", who_text(owner), role.word()),
            ));
        }
    }
    got
}

/// The actor values an ability spell's entries name (archetype 0, and 34
/// under its reading), for opening them when abilities are not applied.
fn ability_avs(store: &Store, max: u64, spell: &FormKey) -> Vec<String> {
    let b = Budget::new(max);
    let Some((r, p)) = store.raw_with_plugin(spell, &b).ok().flatten() else {
        return Vec::new();
    };
    let Ok(list) = fx::effect_list(&r, store.order(), p) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in list {
        let Some(ek) = e.effect else { continue };
        let Some((mr, mp)) = store.raw_with_plugin(&ek, &b).ok().flatten() else {
            continue;
        };
        let Ok(m) = fx::MagicEffect::decode(&mr, store.order(), mp, &b) else {
            continue;
        };
        if let Some(av) = m
            .actor_value
            .filter(|k| store.signature(k) == Some(*b"AVIF"))
        {
            out.push(bind::record_key(&av));
        }
    }
    out
}

/// A perk's ability entries (their spells).
fn abilities(perk: &Perk) -> Vec<FormKey> {
    perk.entries
        .iter()
        .filter_map(|e| match &e.body {
            rec::Body::Ability(Some(s)) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

/// What a perk given to `who` does beyond being held: its abilities applied
/// (`--perk-abilities`) or the actor values they name left open, its quest
/// stage entries counted.
fn gained(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    perk: &FormKey,
    eval: &mut Eval<'_>,
) {
    let Ok((x, _, _)) = read_perk(store, max, perk) else {
        w.perks.count("perks given\tthe perk could not be read");
        return;
    };
    for e in &x.entries {
        if e.kind == kind::QUEST_STAGE {
            w.perks
                .count("perks given\ta quest stage entry: not modelled");
        }
    }
    for s in abilities(&x) {
        if w.perks.sw.abilities && w.effects.sw.on {
            w.perks.using(rules::PERK_ABILITIES);
            w.perks.count("perks given\tan ability applied");
            effects::apply(store, max, w, who, &s, How::Ability, eval);
        } else {
            for av in ability_avs(store, max, &s) {
                w.runstate.avs.open(who, &av);
            }
            w.perks.count(
                "perks given\tan ability not applied: the actor values it names are left open (--perk-abilities)",
            );
        }
    }
}

/// `AddPerk` (and the caller's `--set-perk`): the perk held, its gains.
pub fn add_perk(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    perk: &FormKey,
    eval: &mut Eval<'_>,
) {
    let pk = bind::record_key(perk);
    let was = held(store, max, w, who)
        .map(|h| h.contains_key(&pk))
        .unwrap_or(false);
    if *who == Holder::Player {
        w.runstate.player_perks.insert(pk.clone(), true);
    }
    let e = w
        .perks
        .changes
        .entry((who.key(), pk.clone()))
        .or_insert((false, 0));
    e.0 = true;
    e.1 += 1;
    let req = if w.perks.sw.requirements {
        Some(requirements(store, max, w, who, perk, eval))
    } else {
        None
    };
    let t = now(w);
    w.perks.lines.push((
        t,
        format!(
            "{}: AddPerk {pk}{}{}",
            who_text(who),
            if was { " (already held)" } else { "" },
            match &req {
                None => String::new(),
                Some(Ok(true)) => format!("; requirements met ({})", rules::PERK_REQUIREMENTS),
                Some(Ok(false)) => format!(
                    "; requirements not met, given all the same ({})",
                    rules::PERK_REQUIREMENTS
                ),
                Some(Err(why)) => format!("; requirements undetermined: {why}"),
            }
        ),
    ));
    w.perks.count(format!(
        "natives\tAddPerk on {}",
        if *who == Holder::Player {
            "the player"
        } else {
            "an actor"
        }
    ));
    if !was {
        gained(store, max, w, who, perk, eval);
    }
}

/// `RemovePerk`: the perk no longer held, its abilities' applications
/// ended.
pub fn remove_perk(store: &Store, max: u64, w: &mut World, who: &Holder, perk: &FormKey) {
    let pk = bind::record_key(perk);
    if *who == Holder::Player {
        w.runstate.player_perks.insert(pk.clone(), false);
    }
    w.perks.changes.insert((who.key(), pk.clone()), (false, 0));
    if let Ok((x, _, _)) = read_perk(store, max, perk) {
        for s in abilities(&x) {
            if w.perks.sw.abilities && w.effects.sw.on {
                effects::end_spell(w, who, &bind::record_key(&s), false);
            }
        }
    }
    let t = now(w);
    w.perks
        .lines
        .push((t, format!("{}: RemovePerk {pk}", who_text(who))));
    w.perks.count(format!(
        "natives\tRemovePerk on {}",
        if *who == Holder::Player {
            "the player"
        } else {
            "an actor"
        }
    ));
}

/// The perk naming `perk` in its `NNAM` (the rank before it), read once.
fn previous(store: &Store, max: u64, w: &mut World, perk: &str) -> Option<String> {
    if w.perks.prev.is_none() {
        let mut m = BTreeMap::new();
        let keys: Vec<FormKey> = store
            .winners()
            .filter(|x| !x.deleted && x.signature == *b"PERK")
            .map(|x| store.overrides().form_key(x.key, store.order()))
            .collect();
        for k in keys {
            if let Ok((x, _, _)) = read_perk(store, max, &k) {
                if let Some(n) = x.next {
                    m.insert(bind::record_key(&n), bind::record_key(&k));
                }
            }
        }
        w.perks.prev = Some(m);
    }
    w.perks.prev.as_ref().and_then(|m| m.get(perk).cloned())
}

/// A perk's requirements for `who` (`rules::PERK_REQUIREMENTS`): its
/// `DATA` level at most the holder's level, its own conditions (run-on 0
/// the holder), and holding the perk whose `NNAM` names it.
pub fn requirements(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    perk: &FormKey,
    eval: &mut Eval<'_>,
) -> Result<bool, String> {
    let (x, r, p) = read_perk(store, max, perk).map_err(String::from)?;
    w.perks.using(rules::PERK_REQUIREMENTS);
    let mut open = None;
    if x.data.level > 0 {
        let mut used = Used::new();
        match w.runstate.avs.level(store, max, who, &mut used) {
            Ok(l) if l < i32::from(x.data.level) => return Ok(false),
            Ok(_) => {}
            Err(why) => open = Some(format!("the level: {why}")),
        }
    }
    if let Some(prev) = previous(store, max, w, &bind::record_key(perk)) {
        match held(store, max, w, who) {
            Ok(h) if !h.contains_key(&prev) => return Ok(false),
            Ok(_) => {}
            Err(why) => open = Some(format!("the rank before it: {why}")),
        }
    }
    let own = rec::conditions_at(&r, x.conditions, &Budget::new(max)).unwrap_or_default();
    if !own.is_empty() {
        let mut used = Used::new();
        match eval(w, who, &own, p, &r.source.file, &mut used) {
            Truth::True => {}
            Truth::False => return Ok(false),
            Truth::Undetermined(why) => {
                open = Some(format!(
                    "its conditions: {}",
                    why.first()
                        .map_or("no reason given".to_string(), |x| format!(
                            "function {}: {}",
                            x.function, x.why
                        ))
                ))
            }
        }
        for u in used {
            w.perks.using(u);
        }
    }
    match open {
        Some(why) => Err(why),
        None => Ok(true),
    }
}

/// The perks the caller gives at the start (`--set-perk`), and the
/// player's base-listed perks' abilities, under the model's switches.
pub fn start(store: &Store, max: u64, w: &mut World, eval: &mut Eval<'_>) {
    if !w.perks.sw.on {
        return;
    }
    if let Ok(h) = held(store, max, w, &Holder::Player) {
        for (_, (k, _)) in h {
            if let Ok((x, _, _)) = read_perk(store, max, &k) {
                if !abilities(&x).is_empty() {
                    w.perks
                        .count("start\ta perk the player's base lists has an ability");
                    gained(store, max, w, &Holder::Player, &k, eval);
                }
            }
        }
    }
    for (h, pk) in w.perks.sw.set.clone() {
        let (Some(who), Some(k)) = (Holder::of_key(&h), key_record(&pk)) else {
            continue;
        };
        w.perks.count("start\ta perk the caller gives (--set-perk)");
        add_perk(store, max, w, &who, &k, eval);
    }
}

/// The natives the model observes or answers.
pub const NATIVES: [&str; 4] = [
    "actor.addperk",
    "actor.removeperk",
    "actor.hasperk",
    "game.rewardplayerxp",
];

/// The natives under the model: `AddPerk` and `RemovePerk` on the player
/// (and on actors under `--perk-run-actors`) change the model and return
/// none; `HasPerk` on an actor the run changed is answered under
/// `--perk-run-actors`; `RewardPlayerXP` is taken when the player has an
/// entry on the XP entry point (or its perks are open). Otherwise `None`:
/// the other hosts answer as before.
pub fn native(
    store: &Store,
    max: u64,
    c: &NativeCall,
    w: &mut World,
    eval: &mut Eval<'_>,
) -> Option<Reply> {
    if !w.perks.sw.on {
        return None;
    }
    let full = c.full_name();
    if !NATIVES.contains(&full.as_str()) {
        return None;
    }
    match full.as_str() {
        "actor.addperk" | "actor.removeperk" => {
            let who = crate::runstate::receiver_key(c, w)?;
            if who != "player" && !w.perks.sw.run_actors {
                return None;
            }
            let holder = Holder::of_key(&who)?;
            let perk = crate::runstate::arg_key(c.args.first(), w).and_then(|k| key_record(&k))?;
            w.perks.using(rules::PERK_MODEL);
            if who != "player" {
                w.perks.using(rules::PERK_RUN_ACTORS);
            } else {
                w.perks.using(rules::PERK_BASE_LIST);
            }
            if full == "actor.addperk" {
                add_perk(store, max, w, &holder, &perk, eval);
            } else {
                remove_perk(store, max, w, &holder, &perk);
            }
            Some(Reply::Value(Val::None))
        }
        "actor.hasperk" => {
            let who = crate::runstate::receiver_key(c, w)?;
            if who == "player" || !w.perks.sw.run_actors {
                return None;
            }
            let perk = crate::runstate::arg_key(c.args.first(), w)?;
            let (on, _) = *w.perks.changes.get(&(who, perk))?;
            w.perks.using(rules::PERK_RUN_ACTORS);
            w.perks
                .count("natives\tHasPerk on an actor answered from the run's changes");
            Some(Reply::Value(Val::Bool(on)))
        }
        "game.rewardplayerxp" if w.runstate.avs.on => {
            let n = match c.args.first() {
                Some(Val::Int(i)) => f64::from(*i),
                Some(Val::Float(f)) => f64::from(*f),
                _ => return None,
            };
            let direct = match c.args.get(1) {
                Some(Val::Bool(b)) => *b,
                None => false,
                _ => return None,
            };
            if direct && w.perks.sw.xp_not_direct {
                // PK1: a direct reward takes no perk (20 for 20, the
                // perk held): the run state takes it as before.
                w.perks.using(rules::PERK_XP_GAIN_NOT_DIRECT_PK1);
                w.perks
                    .count("natives\tRewardPlayerXP direct: no perk applies (PK1)");
                return None;
            }
            let mut used = Used::new();
            let gain = w
                .runstate
                .avs
                .reward_gain(store, max, n, direct, &mut used)
                .ok()?;
            let site = if w.perks.sw.xp_gain {
                (true, rules::PERK_XP_GAIN, "--perk-xp-gain")
            } else {
                (
                    w.perks.sw.xp_not_direct,
                    rules::PERK_XP_GAIN_NOT_DIRECT_PK1,
                    "--perk-xp-gain-not-direct",
                )
            };
            let got = entry_point(store, max, w, Role::Xp, &Holder::Player, gain, site, eval);
            if matches!(&got, Ok(a) if a.entries == 0) {
                // No entry: the runstate takes the reward as before.
                return None;
            }
            let got = apply_point(store, max, w, Role::Xp, &Holder::Player, gain, site, eval);
            match got {
                Ok(a) => match w.runstate.avs.add_xp(a.value, &mut used) {
                    Ok(()) => {
                        for u in used {
                            w.perks.using(u);
                        }
                        w.perks.count(
                            "natives\tRewardPlayerXP: the gain changed by the XP entry point",
                        );
                    }
                    Err(why) => {
                        w.runstate.avs.open_xp();
                        w.perks
                            .count(format!("natives\tRewardPlayerXP: the XP is open: {why}"));
                    }
                },
                Err(_) => {
                    w.runstate.avs.open_xp();
                    w.perks.count(
                        "natives\tRewardPlayerXP: the gain is open: the XP and the level are open",
                    );
                }
            }
            Some(Reply::Value(Val::None))
        }
        _ => None,
    }
}

/// The archetype `--perk-ability-archetype-34` reads as archetype 0 in an
/// ability (the census: most ability entries carry it).
pub const ARCHETYPE_34: u32 = 34;

/// A consumed entry under the consumer's magnitude and duration entry
/// points: the entry with its numbers changed, and the reason it is open
/// when either point is.
pub fn consumed_entry(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    e: &fx::EffectEntry,
    eval: &mut Eval<'_>,
) -> (fx::EffectEntry, Option<String>) {
    let mut out = e.clone();
    let sw = w.perks.sw.clone();
    let m = apply_point(
        store,
        max,
        w,
        Role::EffectMagnitude,
        who,
        f64::from(e.magnitude),
        (
            sw.effect_magnitude,
            rules::PERK_EFFECT_MAGNITUDE,
            "--perk-effect-magnitude",
        ),
        eval,
    );
    match m {
        Ok(a) => out.magnitude = a.value as f32,
        Err(why) => {
            return (
                out,
                Some(format!("the consumer's magnitude entry point: {why}")),
            )
        }
    }
    let d = apply_point(
        store,
        max,
        w,
        Role::EffectDuration,
        who,
        f64::from(e.duration),
        (
            sw.effect_duration,
            rules::PERK_EFFECT_DURATION,
            "--perk-effect-duration",
        ),
        eval,
    );
    match d {
        Ok(a) if a.value >= 0.0 && a.value.fract() == 0.0 && a.value <= f64::from(u32::MAX) => {
            out.duration = a.value as u32
        }
        Ok(a) => {
            return (
                out,
                Some(format!(
                    "the consumer's duration entry point gives {}: how a duration that is not a whole number of seconds is kept is not established",
                    a.value
                )),
            )
        }
        Err(why) => return (out, Some(format!("the consumer's duration entry point: {why}"))),
    }
    (out, None)
}

/// [`start`] on a machine, its tabs and requirements evaluated with the
/// host's facts ([`crate::host::Host::conditions`]); the rules relied on go
/// to the run's list.
pub fn start_vm(vm: &mut crate::Vm<'_>, store: &Store) {
    if !vm.world.perks.sw.on {
        return;
    }
    let max = store.limits.max_memory;
    {
        let crate::Vm { host, world, .. } = &mut *vm;
        let mut eval = |w: &mut World,
                        h: &Holder,
                        l: &[fo4_plugin::condition::Condition],
                        p: usize,
                        f: &str,
                        u: &mut Used| {
            host.conditions(w, h, l, p, f, u)
                .unwrap_or_else(|| effects::no_facts(w, h, l, p, f, u))
        };
        start(store, max, world, &mut eval);
    }
    let used: Vec<_> = std::mem::take(&mut vm.world.perks.used)
        .into_iter()
        .chain(std::mem::take(&mut vm.world.effects.used))
        .collect();
    vm.rules.extend(used);
}
