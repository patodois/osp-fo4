//! The effect model (`spec/effects.md`): ingestibles consumed and spells
//! cast apply their effect lists to the actor-value store
//! (`crate::avstore`), each entry with the record's magnitude and duration;
//! the effects end on the run's clock; `HasMagicEffect`, `HasSpell` and
//! condition functions 214 and 264 are answered from the model.
//!
//! Off by default (`quest_run --effects`, with `--actor-values`). EF1
//! (results/ef1-windows-2026-12-06.json of the measuring repository)
//! measured the rules the preset (`--measured`) turns on, each within the
//! cases it covered on the player; what it did not cover stays pending
//! behind its own switch or held by the preset. What the records give
//! (read by `fo4_plugin::effects`, cited there): a magic effect's
//! archetype, actor value and flags, an entry's magnitude, area and
//! duration and its conditions, an ingestible's addiction spell and
//! chance, a spell's type word.
//!
//! - `rules::EFFECT_MODEL` (`--effects`): consuming (`Actor.EquipItem` of
//!   an ALCH) or casting (`Spell.Cast`, `RemoteCast`) applies the list; an
//!   archetype 0 entry changes its actor value under the rules below, any
//!   other archetype changes nothing the model knows and leaves the actor
//!   value it names open. On another actor than the player it rests on
//!   `rules::EFFECT_OTHER_ACTORS` (pending; held by the preset).
//! - Durations on the run's real clock (`rules::EFFECT_DURATION_REAL`).
//! - Which layer of `av_value_layers_av1_v1` a change uses: the modifier
//!   for a magic effect with flag 0x2 over its duration
//!   (`rules::EFFECT_RECOVER_MODIFIER`); a rate per second
//!   (`rules::EFFECT_RATE`) or one change (`rules::EFFECT_INSTANT`) without
//!   it, on EF1's layer by role (`--effect-layer-ef1`: health and action
//!   points on the damage layer, rads with flag 0x4 rising on the
//!   modifier, health with flag 0x4 lowered) or the layer the caller names
//!   (`rules::EFFECT_LAYER_DAMAGE`, `rules::EFFECT_LAYER_MODIFIER`,
//!   pending).
//! - The sign of flag 0x4 on an attribute (`rules::EFFECT_SIGN_DETRIMENTAL`,
//!   EF1's part C; elsewhere open), stacking (`rules::EFFECT_STACK_ADD` from the same source;
//!   `rules::EFFECT_STACK_OTHER_SOURCE`, pending), the order within a list
//!   (`rules::EFFECT_ORDER_RECORD`, pending), conditions read throughout
//!   (`rules::EFFECT_CONDITIONS_CONTINUOUS_EF1`), the rads cut of the
//!   player's health (`rules::EFFECT_RADS_CUT`, in `crate::avstore`), the
//!   addiction odds (`rules::EFFECT_ADDICTION_ODDS_EF1`; the chance from
//!   them, `rules::EFFECT_ADDICTION_ODDS_FIT`, pending), the spell natives
//!   (`rules::EFFECT_NATIVES`, `rules::EFFECT_ADDSPELL_NONE_EF1`;
//!   `rules::EFFECT_ADDSPELL_ABILITY`, pending) and the spells at the start
//!   (`rules::EFFECT_START_SPELL_LISTS`; the effects active then,
//!   `rules::EFFECT_START_EFFECTS`, pending).
//! - Refuted by EF1 and kept for old runs, not the game's:
//!   `--effect-stack refresh`, `--effect-conditions-at-start`,
//!   `--effect-addiction-seed`, `--effect-addspell-constant`.
//!
//! Without a rule the entry, or the actor value it would change, is left
//! open with the reason. Not modelled at all: magic effect scripts (VMAD),
//! area, resistance to an effect, enchantments of worn items, perk entry
//! points, and what consuming does to the item's count (the inventory
//! model's `EquipItem` runs as before).
use crate::{
    avstore::{ActorValues, Holder, Role, Used},
    bind,
    data::key_record,
    host::{NativeCall, Reply},
    rules,
    world::{Clock, Val, World},
};
use fo4_core::Budget;
use fo4_plugin::{
    condition::Condition,
    effects::{self as rec, flag, EffectEntry, Ingestible, MagicEffect},
    stats::ActorLevel,
    typed::Store,
    FormKey, Record,
};
use std::collections::BTreeMap;

/// The value layer a rate or an instant change uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Damage,
    Modifier,
}
impl Layer {
    fn parse(s: &str) -> Option<Layer> {
        match s {
            "damage" => Some(Layer::Damage),
            "modifier" => Some(Layer::Modifier),
            _ => None,
        }
    }
    fn rule(self) -> &'static str {
        match self {
            Layer::Damage => rules::EFFECT_LAYER_DAMAGE,
            Layer::Modifier => rules::EFFECT_LAYER_MODIFIER,
        }
    }
    fn word(self) -> &'static str {
        match self {
            Layer::Damage => "damage",
            Layer::Modifier => "modifier",
        }
    }
}

/// What the same magic effect applied again while active does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stack {
    Add,
    Refresh,
}

/// The model's switches, each off by default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Switches {
    /// `--effects`.
    pub on: bool,
    /// `--effect-duration-real`.
    pub duration_real: bool,
    /// `--effect-recover-modifier`.
    pub recover_modifier: bool,
    /// `--effect-rate-per-second`.
    pub rate: bool,
    /// `--effect-instant`.
    pub instant: bool,
    /// `--effect-change-layer damage|modifier`.
    pub layer: Option<Layer>,
    /// `--effect-change-layer-for AVIF damage|modifier` (repeated), by the
    /// actor value's record key; over [`Switches::layer`].
    pub layer_for: Vec<(String, Layer)>,
    /// `--effect-layer-ef1`: EF1's layers and signs for health, action
    /// points and rads (`rules::EFFECT_LAYER_DAMAGE_EF1`,
    /// `rules::EFFECT_LAYER_RADS_EF1`, `rules::EFFECT_SIGN_HEALTH_EF1`).
    pub layer_ef1: bool,
    /// `--effect-sign-detrimental`.
    pub sign_detrimental: bool,
    /// `--effect-stack add|refresh`.
    pub stack: Option<Stack>,
    /// `--effect-stack-add`: the same source again adds
    /// (`rules::EFFECT_STACK_ADD`).
    pub stack_add: bool,
    /// `--effect-stack-other-source` (with `--effect-stack-add`).
    pub stack_other_source: bool,
    /// `--effect-order-record`.
    pub order_record: bool,
    /// `--effect-conditions-at-start` (refuted by EF1, kept for old runs).
    pub conditions_at_start: bool,
    /// `--effect-conditions-continuous`.
    pub conditions_continuous: bool,
    /// `--effect-rads-cut-health` (the cut itself is the store's,
    /// `ActorValues::rads_cut`).
    pub rads_cut: bool,
    /// `--effect-addiction-seed SEED` (refuted by EF1, kept for old runs).
    pub addiction_seed: Option<u64>,
    /// `--effect-addiction-odds`.
    pub addiction_odds: bool,
    /// `--effect-addiction-odds-fit SEED` (with `--effect-addiction-odds`).
    pub addiction_fit: Option<u64>,
    /// `--effect-natives`.
    pub natives: bool,
    /// `--effect-addspell-constant` (refuted by EF1, kept for old runs).
    pub addspell_constant: bool,
    /// `--effect-addspell-types` (with `--effect-natives`).
    pub addspell_types: bool,
    /// `--effect-addspell-ability` (with `--effect-addspell-types`).
    pub addspell_ability: bool,
    /// `--effect-start-spell-lists`.
    pub start_spell_lists: bool,
}

fn key_arg(a: &[String], i: usize, usage: &'static str) -> Result<FormKey, &'static str> {
    a.get(i)
        .and_then(|k| crate::player::parse_key(k))
        .ok_or(usage)
}

impl Switches {
    /// The switches without values: (switch, what it does with its rule's
    /// status, whether it is on).
    fn flags(&self) -> [(&'static str, &'static str, bool); 18] {
        [
            ("--effect-duration-real", "an entry's EFIT duration is seconds of the run's real clock (EF1)", self.duration_real),
            ("--effect-recover-modifier", "an archetype 0 entry with magic effect flag 0x2 moves the modifier layer over its duration (EF1)", self.recover_modifier),
            ("--effect-rate-per-second", "an archetype 0 entry without flag 0x2 and with a duration changes its actor value by its magnitude every second (EF1)", self.rate),
            ("--effect-instant", "an archetype 0 entry without flag 0x2 and without a duration changes its actor value once (EF1)", self.instant),
            ("--effect-layer-ef1", "health and action points on the damage layer, rads with flag 0x4 rising on the modifier layer, health with flag 0x4 lowered (EF1); other actor values open", self.layer_ef1),
            ("--effect-sign-detrimental", "magic effect flag 0x4 negates the change of an attribute (EF1 part C); other actor values and a fall below 1 open", self.sign_detrimental),
            ("--effect-stack-add", "the same magic effect from the same source again while active adds a second instance (EF1)", self.stack_add),
            ("--effect-stack-other-source", "the same magic effect from another source again while active adds a second instance (pending; found after EF1's data)", self.stack_other_source),
            ("--effect-order-record", "the entries of one list apply in stored order (pending)", self.order_record),
            ("--effect-conditions-at-start", "an entry's and its magic effect's conditions are evaluated once as it applies, run-on 0 the target (refuted by EF1; not the game's)", self.conditions_at_start),
            ("--effect-conditions-continuous", "an entry's conditions are read as it applies and, for a rate, again at each native call and application (EF1)", self.conditions_continuous),
            ("--effect-rads-cut-health", "the player's health is at most its maximum less the rads actor value (EF1, at a maximum of 1000 only; other maximums open)", self.rads_cut),
            ("--effect-addiction-odds", "the odds actor value rises by a dose's flag 0x4 entry and goes back to its base with the cure's; whether a dose addicts is open (EF1)", self.addiction_odds),
            ("--effect-natives", "AddSpell, RemoveSpell and DispelSpell change the model; HasMagicEffect and HasSpell are answered from it (EF1)", self.natives),
            ("--effect-addspell-constant", "a spell AddSpell adds stays until RemoveSpell, its flag 0x2 entries on the modifier layer (refuted by EF1; not the game's)", self.addspell_constant),
            ("--effect-addspell-types", "AddSpell of a plain or an addiction spell applies none of its entries (EF1); other types open", self.addspell_types),
            ("--effect-addspell-ability", "AddSpell of an ability applies its entries until RemoveSpell (pending; found after EF1's data)", self.addspell_ability),
            ("--effect-start-spell-lists", "at the start an actor has exactly the spells of its base's and its race's SPLO lists (EF1); the effects active then are pending (effect_start_effects_v1)", self.start_spell_lists),
        ]
    }

    /// Takes the switches out of `a` (the stage sweep's and `quest_run`'s
    /// command lines).
    pub fn take(a: &mut Vec<String>) -> Result<Self, &'static str> {
        let mut s = Self::default();
        let mut flag = |name: &str| {
            let on = a.iter().any(|x| x == name);
            a.retain(|x| x != name);
            on
        };
        s.on = flag("--effects");
        s.duration_real = flag("--effect-duration-real");
        s.recover_modifier = flag("--effect-recover-modifier");
        s.rate = flag("--effect-rate-per-second");
        s.instant = flag("--effect-instant");
        s.layer_ef1 = flag("--effect-layer-ef1");
        s.sign_detrimental = flag("--effect-sign-detrimental");
        s.stack_add = flag("--effect-stack-add");
        s.stack_other_source = flag("--effect-stack-other-source");
        s.order_record = flag("--effect-order-record");
        s.conditions_at_start = flag("--effect-conditions-at-start");
        s.conditions_continuous = flag("--effect-conditions-continuous");
        s.rads_cut = flag("--effect-rads-cut-health");
        s.addiction_odds = flag("--effect-addiction-odds");
        s.natives = flag("--effect-natives");
        s.addspell_constant = flag("--effect-addspell-constant");
        s.addspell_types = flag("--effect-addspell-types");
        s.addspell_ability = flag("--effect-addspell-ability");
        s.start_spell_lists = flag("--effect-start-spell-lists");
        if let Some(i) = a.iter().position(|x| x == "--effect-change-layer") {
            let usage = "--effect-change-layer damage|modifier";
            s.layer = Some(a.get(i + 1).and_then(|x| Layer::parse(x)).ok_or(usage)?);
            a.drain(i..i + 2);
        }
        while let Some(i) = a.iter().position(|x| x == "--effect-change-layer-for") {
            let usage = "--effect-change-layer-for PLUGIN:OBJECTID damage|modifier";
            let k = key_arg(a, i + 1, usage)?;
            let l = a.get(i + 2).and_then(|x| Layer::parse(x)).ok_or(usage)?;
            s.layer_for.push((bind::record_key(&k), l));
            a.drain(i..i + 3);
        }
        if let Some(i) = a.iter().position(|x| x == "--effect-stack") {
            let usage = "--effect-stack add|refresh";
            s.stack = Some(match a.get(i + 1).map(String::as_str) {
                Some("add") => Stack::Add,
                Some("refresh") => Stack::Refresh,
                _ => return Err(usage),
            });
            a.drain(i..i + 2);
        }
        s.addiction_seed = seed_arg(
            a,
            "--effect-addiction-seed",
            "--effect-addiction-seed SEED (an unsigned integer)",
        )?;
        s.addiction_fit = seed_arg(
            a,
            "--effect-addiction-odds-fit",
            "--effect-addiction-odds-fit SEED (an unsigned integer)",
        )?;
        if !s.on && s != Self::default() {
            return Err("the effect model's switches need --effects");
        }
        for (bad, why) in [
            (
                s.addspell_constant && !s.natives,
                "--effect-addspell-constant needs --effect-natives",
            ),
            (
                s.addspell_types && !s.natives,
                "--effect-addspell-types needs --effect-natives",
            ),
            (
                s.addspell_types && s.addspell_constant,
                "--effect-addspell-types and --effect-addspell-constant exclude each other",
            ),
            (
                s.addspell_ability && !s.addspell_types,
                "--effect-addspell-ability needs --effect-addspell-types",
            ),
            (
                s.stack_add && s.stack.is_some(),
                "--effect-stack-add and --effect-stack exclude each other",
            ),
            (
                s.stack_other_source && !s.stack_add,
                "--effect-stack-other-source needs --effect-stack-add",
            ),
            (
                s.conditions_continuous && s.conditions_at_start,
                "--effect-conditions-continuous and --effect-conditions-at-start exclude each other",
            ),
            (
                s.addiction_odds && s.addiction_seed.is_some(),
                "--effect-addiction-odds and --effect-addiction-seed exclude each other",
            ),
            (
                s.addiction_fit.is_some() && !s.addiction_odds,
                "--effect-addiction-odds-fit needs --effect-addiction-odds",
            ),
        ] {
            if bad {
                return Err(why);
            }
        }
        Ok(s)
    }
    /// The number of command-line words the switches took.
    pub fn words(&self) -> usize {
        usize::from(self.on)
            + self.flags().iter().filter(|(_, _, on)| *on).count()
            + 2 * usize::from(self.layer.is_some())
            + 3 * self.layer_for.len()
            + 2 * usize::from(self.stack.is_some())
            + 2 * usize::from(self.addiction_seed.is_some())
            + 2 * usize::from(self.addiction_fit.is_some())
    }
    /// The census lines of the switches on.
    pub fn census_lines(&self) -> Vec<String> {
        if !self.on {
            return Vec::new();
        }
        let mut out = vec![
            "switch: the effect model: EquipItem of an ingestible, Cast and RemoteCast apply the record's effect list, archetype 0 entries to their actor value, others leaving it open (EF1; --effects)".to_string(),
        ];
        for (s, what, on) in self.flags() {
            if on {
                out.push(format!("switch: {what} ({s})"));
            }
        }
        if let Some(l) = self.layer {
            out.push(format!(
                "switch: a rate or instant change uses the {} layer (pending; --effect-change-layer)",
                l.word()
            ));
        }
        if !self.layer_for.is_empty() {
            out.push(format!(
                "switch: {} actor value(s) with a layer of their own (pending; --effect-change-layer-for)",
                self.layer_for.len()
            ));
        }
        match self.stack {
            Some(Stack::Add) => out.push("switch: the same magic effect again while active adds a second instance, from the same source (EF1) or another (pending) (--effect-stack add)".into()),
            Some(Stack::Refresh) => out.push("switch: the same magic effect again while active replaces the first (refuted by EF1; not the game's; --effect-stack refresh)".into()),
            None => {}
        }
        if self.addiction_seed.is_some() {
            out.push("switch: the addiction chance of ENIT drawn by the declared source with the caller's seed (refuted by EF1; not the game's; --effect-addiction-seed)".into());
        }
        if self.addiction_fit.is_some() {
            out.push("switch: a dose addicts with chance odds before the dose / 65, clamped, drawn by the declared source with the caller's seed (pending; fitted after EF1's data; --effect-addiction-odds-fit)".into());
        }
        out
    }
}

fn seed_arg(
    a: &mut Vec<String>,
    name: &str,
    usage: &'static str,
) -> Result<Option<u64>, &'static str> {
    let Some(i) = a.iter().position(|x| x == name) else {
        return Ok(None);
    };
    let v = a
        .get(i + 1)
        .and_then(|x| x.parse::<u64>().ok())
        .ok_or(usage)?;
    a.drain(i..i + 2);
    Ok(Some(v))
}

impl Switches {
    fn layer_of(&self, av: &str) -> Option<Layer> {
        self.layer_for
            .iter()
            .find(|(k, _)| k == av)
            .map(|(_, l)| *l)
            .or(self.layer)
    }
}

/// What an application does to its actor value.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// No actor value the model changes (an archetype other than 0 naming
    /// none).
    Nothing,
    /// The modifier moved by this at the start and back at the end.
    Modifier(f32),
    /// This much a second on the layer.
    Rate(f32, Layer),
    /// Once, as it applies.
    Instant(f32, Layer),
    /// The modifier back to 0 when this is at least the modifier, else
    /// left open (the cure's odds entry, `rules::EFFECT_ADDICTION_ODDS_EF1`).
    Base(f32),
    /// Left open, with the reason.
    Open(String),
}

/// When an application ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    /// As it applies (duration 0).
    Now,
    /// At this second of the real clock.
    At(f64),
    /// Not before a `RemoveSpell`.
    Never,
    /// Not established.
    Unknown,
}

/// How a source came to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Consume,
    Cast,
    /// `AddSpell`, or an addiction.
    Added,
    /// A held perk's ability (`crate::perks`, `--perk-abilities`).
    Ability,
}
impl How {
    fn word(self) -> &'static str {
        match self {
            How::Consume => "consumes",
            How::Cast => "is the target of a cast of",
            How::Added => "is given",
            How::Ability => "holds a perk with the ability",
        }
    }
}

/// One application of one entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    pub who: Holder,
    /// The SPEL, ALCH or ENCH, by record key.
    pub source: String,
    /// The MGEF, by record key.
    pub effect: String,
    /// The actor value it changes or leaves open, by record key.
    pub av: Option<String>,
    pub change: Change,
    pub start: f64,
    pub end: End,
    /// Up to when a rate is applied.
    pub done: f64,
    /// Whether it applied at all is known (false: its conditions are
    /// undetermined or not evaluated).
    pub sure: bool,
    /// Why it is not sure, when the reason is not its conditions.
    pub why: Option<String>,
    pub finished: bool,
    pub rules: Vec<&'static str>,
    /// The entry's own conditions, read again during the effect
    /// (`rules::EFFECT_CONDITIONS_CONTINUOUS_EF1`): the list, the plugin
    /// and the file its FormIDs resolve through.
    pub conds: Option<CondList>,
    /// Whether a rate runs now (its conditions held at the last read).
    pub running: bool,
}

/// A spell a holder has, has lost, or may have.
#[derive(Debug, Clone, PartialEq)]
pub enum SpellState {
    Held,
    Removed,
    /// Not held: an addiction leaves `HasSpell` of its spell 0
    /// (`rules::EFFECT_ADDICTION_ODDS_EF1`).
    Absent,
    Open(&'static str),
}

/// A start spell's entries: (magic effect key, whether the entry carries
/// conditions), or why the spell is not read.
pub type SpellEntries = Result<Vec<(String, bool)>, &'static str>;

/// The spells an actor has at the start under
/// `rules::EFFECT_START_SPELL_LISTS`: each spell of its base's and its
/// race's `SPLO`, with its entries' magic effects and whether an entry
/// carries conditions; a listed spell that is not a readable SPEL gives a
/// reason instead.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartState {
    pub spells: BTreeMap<String, SpellEntries>,
}

impl StartState {
    /// Whether a magic effect (record key) is active at the start: an
    /// entry of a listed spell not `removed`; open where such an entry has
    /// conditions or a listed spell is not read.
    pub fn has_effect(
        &self,
        effect: &str,
        removed: impl Fn(&str) -> bool,
    ) -> Result<bool, &'static str> {
        let mut open = None;
        for (spell, entries) in &self.spells {
            if removed(spell) {
                continue;
            }
            match entries {
                Ok(v) => {
                    for (m, cond) in v {
                        if m == effect {
                            if *cond {
                                open = Some("a start spell's entry with conditions: whether it is active is not modelled");
                            } else {
                                return Ok(true);
                            }
                        }
                    }
                }
                Err(why) => open = Some(why),
            }
        }
        match open {
            Some(why) => Err(why),
            None => Ok(false),
        }
    }
}

/// The model's state (kept in [`World`]).
#[derive(Debug, Default)]
pub struct Effects {
    pub sw: Switches,
    pub active: Vec<Active>,
    /// By holder key, then spell key.
    pub spells: BTreeMap<String, BTreeMap<String, SpellState>>,
    /// The start state by holder key, read when first asked.
    pub starts: BTreeMap<String, Result<StartState, &'static str>>,
    /// Addiction draws so far by (holder key, ingestible key).
    pub draws: BTreeMap<(String, String), u64>,
    /// Changes due at a later second (the addiction count at the end of
    /// the item's effects), in order of entry.
    pub later: Vec<Later>,
    /// (real-time second, line), in order.
    pub lines: Vec<(f64, String)>,
    pub counts: BTreeMap<String, u64>,
    /// Rules relied on, taken by the host.
    pub used: Vec<&'static str>,
}

impl Effects {
    pub fn count(&mut self, k: impl Into<String>) {
        *self.counts.entry(k.into()).or_default() += 1;
    }
    fn using(&mut self, r: &'static str) {
        if !self.used.contains(&r) {
            self.used.push(r);
        }
    }
}

/// A change of an actor value due at a later second of the real clock.
#[derive(Debug, Clone, PartialEq)]
pub struct Later {
    pub at: f64,
    pub who: Holder,
    pub av: String,
    /// Added to the modifier, or `None`: the value left open.
    pub add: Option<f32>,
    pub rule: &'static str,
    pub done: bool,
}

/// Evaluates a condition list for an entry, run-on 0 the target: the
/// list, the plugin and file its FormIDs resolve through.
pub type Eval<'e> =
    dyn FnMut(&mut World, &Holder, &[Condition], usize, &str, &mut Used) -> crate::cond::Truth + 'e;

/// An evaluator that leaves every list undetermined (no facts).
pub fn no_facts(
    _: &mut World,
    _: &Holder,
    _: &[Condition],
    _: usize,
    _: &str,
    _: &mut Used,
) -> crate::cond::Truth {
    crate::cond::Truth::Undetermined(vec![crate::cond::Why {
        function: 0,
        why: "no condition facts are given",
    }])
}

fn now(w: &World) -> f64 {
    w.now[Clock::Real as usize]
}

fn apply_layer(avs: &mut ActorValues, who: &Holder, av: &str, x: f32, l: Layer) {
    match l {
        Layer::Modifier => avs.modify(who, av, x),
        Layer::Damage if x >= 0.0 => avs.restore(who, av, x),
        Layer::Damage => avs.damage(who, av, -x),
    }
}

fn who_text(avs: &ActorValues, who: &Holder) -> String {
    let _ = avs;
    match who {
        Holder::Player => "the player".into(),
        Holder::Ref(k) => bind::record_key(k),
    }
}

fn av_text(avs: &ActorValues, av: &str) -> String {
    avs.role_of(av)
        .map_or_else(|| av.to_string(), |r| r.word().to_string())
}

fn change_text(c: &Change) -> String {
    match c {
        Change::Nothing => "no actor value changed".into(),
        Change::Modifier(x) => format!("modifier {x:+}"),
        Change::Rate(x, l) => format!("{x:+} a second on the {} layer", l.word()),
        Change::Instant(x, l) => format!("{x:+} once on the {} layer", l.word()),
        Change::Base(x) => format!("back to its base (a lowering of {x})"),
        Change::Open(why) => format!("open: {why}"),
    }
}

/// Ends one application: a modifier moved back.
fn finish(a: &mut Active, avs: &mut ActorValues) {
    if a.finished {
        return;
    }
    if let (Change::Modifier(x), Some(av)) = (&a.change, &a.av) {
        avs.modify(&a.who, av, -x);
    }
    a.finished = true;
}

/// Brings every application up to the run's real clock: rates applied for
/// the seconds elapsed (up to their end) while they run, applications past
/// their end ended, changes due by now made.
pub fn advance(w: &mut World) {
    if w.effects.active.iter().all(|a| a.finished) && w.effects.later.iter().all(|l| l.done) {
        return;
    }
    let t = now(w);
    let World {
        effects, runstate, ..
    } = w;
    let avs = &mut runstate.avs;
    let mut ended = Vec::new();
    for a in effects.active.iter_mut().filter(|a| !a.finished) {
        let until = match a.end {
            End::At(e) => e.min(t),
            _ => t,
        };
        if let (Change::Rate(x, l), Some(av)) = (&a.change, &a.av) {
            let dt = until - a.done;
            if dt > 0.0 {
                if a.running {
                    apply_layer(avs, &a.who, av, *x * dt as f32, *l);
                }
                a.done = until;
            }
        }
        if let End::At(e) = a.end {
            if t >= e {
                finish(a, avs);
                ended.push((
                    e,
                    format!(
                        "{}: {} from {} ends ({})",
                        who_text(avs, &a.who),
                        a.effect,
                        a.source,
                        a.av.as_deref()
                            .map_or("no actor value".into(), |k| av_text(avs, k))
                    ),
                ));
            }
        }
    }
    for l in effects.later.iter_mut().filter(|l| !l.done && t >= l.at) {
        l.done = true;
        match l.add {
            Some(x) => avs.modify(&l.who, &l.av, x),
            None => avs.open(&l.who, &l.av),
        }
        ended.push((
            l.at,
            format!(
                "{}: {} {} at the end of the item's effects ({})",
                who_text(avs, &l.who),
                av_text(avs, &l.av),
                l.add
                    .map_or("left open".to_string(), |x| format!("modifier {x:+}")),
                l.rule
            ),
        ));
    }
    for (e, l) in ended {
        effects.count(if l.contains("at the end of the item's effects") {
            "addiction\tthe count changed at the end of the item's effects"
        } else {
            "applications\tended at their duration"
        });
        effects.lines.push((e, l));
    }
}

/// Reads again the conditions of every rate that runs under
/// `rules::EFFECT_CONDITIONS_CONTINUOUS_EF1` (after [`advance`], which ran
/// them up to now with their last reading): one whose truth changed starts
/// or stops from now; one now undetermined leaves its actor value open and
/// ends.
pub fn reread(w: &mut World, eval: &mut Eval<'_>) {
    let todo: Vec<(usize, Holder, Vec<Condition>, usize, String)> = w
        .effects
        .active
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.finished)
        .filter_map(|(i, a)| {
            a.conds
                .as_ref()
                .map(|(l, p, f)| (i, a.who.clone(), l.clone(), *p, f.clone()))
        })
        .collect();
    if todo.is_empty() {
        return;
    }
    let t = now(w);
    for (i, who, list, plugin, file) in todo {
        let mut used = Used::new();
        let truth = eval(w, &who, &list, plugin, &file, &mut used);
        for u in used {
            w.effects.using(u);
        }
        let World {
            effects, runstate, ..
        } = &mut *w;
        let avs = &mut runstate.avs;
        let a = &mut effects.active[i];
        let what = match truth {
            crate::cond::Truth::True if !a.running => "its conditions now hold: it runs",
            crate::cond::Truth::False if a.running => "its conditions no longer hold: it stops",
            crate::cond::Truth::True | crate::cond::Truth::False => continue,
            crate::cond::Truth::Undetermined(_) => {
                if let Some(av) = &a.av {
                    avs.open(&a.who, av);
                }
                a.finished = true;
                a.sure = false;
                "its conditions are now undetermined: its actor value is left open"
            }
        };
        a.running = matches!(truth, crate::cond::Truth::True);
        let line = format!(
            "{}: {} from {}: {what} ({})",
            who_text(avs, &a.who),
            a.effect,
            a.source,
            rules::EFFECT_CONDITIONS_CONTINUOUS_EF1
        );
        effects.count(format!("entries\tconditions read again: {what}"));
        effects.lines.push((t, line));
    }
}

/// A condition list with the plugin and the file its FormIDs resolve
/// through.
pub type CondList = (Vec<Condition>, usize, String);

/// The plan of one entry before stacking and order.
#[derive(Debug, Clone)]
struct Plan {
    effect: String,
    av: Option<String>,
    change: Change,
    end: End,
    sure: bool,
    why: Option<String>,
    skip: bool,
    rules: Vec<&'static str>,
    /// Under `rules::EFFECT_CONDITIONS_CONTINUOUS_EF1`: the entry's own
    /// conditions, whether its magic effect has conditions of its own, and
    /// whether they held as it applied.
    cont: Option<(CondList, bool, bool)>,
}

fn read(store: &Store, max: u64, k: &FormKey) -> Option<(Record, usize)> {
    store.raw_with_plugin(k, &Budget::new(max)).ok().flatten()
}

/// The magic effect of an entry and the actor value it names (an AVIF).
fn magic_effect(
    store: &Store,
    max: u64,
    k: &FormKey,
) -> Result<(MagicEffect, Record, usize), &'static str> {
    let (r, p) = read(store, max, k).ok_or("the entry's magic effect could not be read")?;
    if r.signature != *b"MGEF" {
        return Err("the entry names no MGEF");
    }
    let m = MagicEffect::decode(&r, store.order(), p, &Budget::new(max))
        .map_err(|_| "the entry's magic effect could not be read")?;
    Ok((m, r, p))
}

#[allow(clippy::too_many_arguments)]
fn plan(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    src: (&Record, usize),
    e: &EffectEntry,
    how: How,
    eval: &mut Eval<'_>,
) -> Plan {
    let mut p = plan_change(store, max, w, who, src, e, how, eval);
    // Conditions read throughout (`rules::EFFECT_CONDITIONS_CONTINUOUS_EF1`):
    // an instant applies when they hold as it applies; a rate stays and runs
    // while they hold; what EF1 did not cover is left open.
    if let Some((_, own, held)) = &p.cont {
        let (own, held) = (*own, *held);
        let open = match &p.change {
            Change::Instant(..) | Change::Base(_) if !held => {
                p.skip = true;
                None
            }
            Change::Instant(..) | Change::Base(_) => None,
            Change::Rate(..) if own => Some(
                "a rate whose magic effect has conditions of its own: when they are read is not covered by EF1",
            ),
            Change::Rate(..) => None,
            Change::Modifier(_) => Some(
                "a modifier entry with conditions: whether it follows them is not covered by EF1",
            ),
            Change::Nothing | Change::Open(_) => None,
        };
        if let Some(why) = open {
            p.change = Change::Open(why.into());
            p.sure = false;
            p.cont = None;
            p.rules.retain(|r| BEFORE_CHANGE.contains(r));
        } else if !matches!(p.change, Change::Rate(..)) {
            p.cont = None;
        }
    }
    p
}

#[allow(clippy::too_many_arguments)]
fn plan_change(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    src: (&Record, usize),
    e: &EffectEntry,
    how: How,
    eval: &mut Eval<'_>,
) -> Plan {
    let sw = w.effects.sw.clone();
    let t = now(w);
    let mut p = Plan {
        effect: e.effect.as_ref().map_or("none".into(), bind::record_key),
        av: None,
        change: Change::Nothing,
        end: End::Unknown,
        sure: true,
        why: None,
        skip: false,
        rules: vec![rules::EFFECT_MODEL],
        cont: None,
    };
    let Some(ek) = e.effect.clone() else {
        p.change = Change::Open("the entry names no magic effect".into());
        return p;
    };
    let (m, mr, mp) = match magic_effect(store, max, &ek) {
        Ok(x) => x,
        Err(why) => {
            p.change = Change::Open(why.into());
            p.sure = false;
            return p;
        }
    };
    p.av = m
        .actor_value
        .as_ref()
        .filter(|k| store.signature(k) == Some(*b"AVIF"))
        .map(bind::record_key);
    let (src_r, src_p) = src;
    // An added spell: how long it lasts.
    let spell_type = rec::spell_type_word(src_r);
    let ability = spell_type == Some(rec::spell_type::ABILITY);
    let constant = match how {
        How::Added if sw.addspell_types => {
            (ability && sw.addspell_ability).then_some(rules::EFFECT_ADDSPELL_ABILITY)
        }
        How::Added => sw
            .addspell_constant
            .then_some(rules::EFFECT_ADDSPELL_CONSTANT),
        _ => None,
    };
    // The end.
    p.end = match how {
        How::Added => match constant {
            Some(r) => {
                p.rules.push(r);
                End::Never
            }
            None => End::Unknown,
        },
        // While the perk is held (the perk model's rule, kept by it).
        How::Ability => End::Never,
        _ if e.duration == 0 => End::Now,
        _ if sw.duration_real => {
            p.rules.push(rules::EFFECT_DURATION_REAL);
            End::At(t + f64::from(e.duration))
        }
        _ => End::Unknown,
    };
    // Conditions.
    let mine = rec::conditions_at(src_r, e.conditions, &Budget::new(max)).unwrap_or_default();
    let own = rec::conditions_at(&mr, m.conditions, &Budget::new(max)).unwrap_or_default();
    let conditional = e.conditions.is_some() || m.conditions.is_some();
    if conditional {
        if !sw.conditions_at_start && !sw.conditions_continuous {
            p.sure = false;
            p.change = Change::Open(
                "the entry or its magic effect has conditions: when they are read is not established (--effect-conditions-continuous)".into(),
            );
            return p;
        }
        p.rules.push(if sw.conditions_continuous {
            rules::EFFECT_CONDITIONS_CONTINUOUS_EF1
        } else {
            rules::EFFECT_CONDITIONS_AT_START
        });
        let mut used = Used::new();
        let mut truth = crate::cond::Truth::True;
        for (list, plugin, file) in [
            (&mine, src_p, src_r.source.file.as_str()),
            (&own, mp, mr.source.file.as_str()),
        ] {
            if list.is_empty() {
                continue;
            }
            match eval(w, who, list, plugin, file, &mut used) {
                crate::cond::Truth::True => {}
                crate::cond::Truth::False => {
                    truth = crate::cond::Truth::False;
                    break;
                }
                u => truth = u,
            }
        }
        for u in used {
            w.effects.using(u);
        }
        match truth {
            crate::cond::Truth::Undetermined(why) => {
                p.sure = false;
                p.change = Change::Open(format!(
                    "its conditions are undetermined: {}",
                    why.first()
                        .map_or("no reason given".to_string(), |x| format!(
                            "function {}: {}",
                            x.function, x.why
                        ))
                ));
                return p;
            }
            crate::cond::Truth::False if !sw.conditions_continuous => {
                p.skip = true;
                return p;
            }
            t => {
                if sw.conditions_continuous {
                    p.cont = Some((
                        (mine.clone(), src_p, src_r.source.file.clone()),
                        !own.is_empty(),
                        matches!(t, crate::cond::Truth::True),
                    ));
                }
            }
        }
    }
    let as_34 =
        how == How::Ability && m.archetype == crate::perks::ARCHETYPE_34 && w.perks.sw.archetype_34;
    if as_34 {
        p.rules.push(rules::PERK_ABILITY_ARCHETYPE_34);
    }
    if m.archetype != rec::VALUE_MODIFIER && !as_34 {
        if m.scripted {
            w.effects
                .count("entries\ta magic effect's scripts are not run");
        }
        if p.av.is_some() {
            p.change = Change::Open(format!("archetype {} is not modelled", m.archetype));
        }
        return p;
    }
    let Some(av) = p.av.clone() else {
        p.change = Change::Open("an archetype 0 magic effect naming no AVIF".into());
        return p;
    };
    if m.has(flag::NO_MAGNITUDE) {
        p.change = Change::Open("a magic effect flagged without magnitude (0x100)".into());
        return p;
    }
    if m.has(flag::NO_DURATION) && e.duration > 0 {
        p.change =
            Change::Open("a magic effect flagged without duration (0x80) with a duration".into());
        return p;
    }
    let mut x = e.magnitude;
    if !x.is_finite() {
        p.change = Change::Open("a magnitude that is not finite".into());
        return p;
    }
    let recover = m.has(flag::RECOVER);
    let det = m.has(flag::DETRIMENTAL);
    // EF1's actor values: the odds and, under its layers, health, action
    // points and rads.
    let role = w.runstate.avs.role_of(&av);
    let fed = matches!(how, How::Consume | How::Cast);
    if fed && !recover && sw.addiction_odds && role == Some(Role::AddictionOdds) {
        p.rules.push(rules::EFFECT_ADDICTION_ODDS_EF1);
        p.change = if e.duration > 0 || x < 0.0 {
            Change::Open(
                "an odds entry with a duration or a negative magnitude: not covered by EF1".into(),
            )
        } else if !sw.instant {
            Change::Open("a change without a duration: not established (--effect-instant)".into())
        } else if det {
            p.rules.push(rules::EFFECT_INSTANT);
            Change::Instant(x, Layer::Modifier)
        } else {
            p.rules.push(rules::EFFECT_INSTANT);
            Change::Base(x)
        };
        return p;
    }
    if fed
        && !recover
        && sw.layer_ef1
        && matches!(
            role,
            Some(Role::Health) | Some(Role::ActionPoints) | Some(Role::Rads)
        )
    {
        if p.end == End::Unknown {
            p.change = Change::Open(
                "its duration's clock is not established (--effect-duration-real)".into(),
            );
            return p;
        }
        let d = e.duration > 0;
        let (change, extra): (Result<Change, &str>, &[&'static str]) = match role {
            Some(Role::Rads) if det && !d && x > 0.0 => (
                Ok(Change::Instant(x, Layer::Modifier)),
                &[rules::EFFECT_LAYER_RADS_EF1],
            ),
            Some(Role::Rads) => (
                Err("a rads entry without flag 0x4, with a duration or not rising: not covered by EF1"),
                &[],
            ),
            Some(Role::Health) if det && !d && x > 0.0 => (
                Ok(Change::Instant(-x, Layer::Damage)),
                &[rules::EFFECT_LAYER_DAMAGE_EF1, rules::EFFECT_SIGN_HEALTH_EF1],
            ),
            _ if det => (
                Err("flag 0x4 on this entry: its sign is not covered by EF1 (--effect-sign-detrimental)"),
                &[],
            ),
            _ if x < 0.0 => (
                Err("a negative magnitude without flag 0x4: not covered by EF1"),
                &[],
            ),
            _ if d => (
                Ok(Change::Rate(x, Layer::Damage)),
                &[rules::EFFECT_LAYER_DAMAGE_EF1],
            ),
            _ => (
                Ok(Change::Instant(x, Layer::Damage)),
                &[rules::EFFECT_LAYER_DAMAGE_EF1],
            ),
        };
        p.change = match change {
            Err(why) => Change::Open(why.into()),
            Ok(c @ Change::Rate(..)) if !sw.rate => {
                let _ = c;
                Change::Open(
                    "a change over a duration without flag 0x2: its rate is not established (--effect-rate-per-second)".into(),
                )
            }
            Ok(c @ Change::Instant(..)) if !sw.instant => {
                let _ = c;
                Change::Open(
                    "a change without a duration: not established (--effect-instant)".into(),
                )
            }
            Ok(c) => {
                p.rules.extend_from_slice(extra);
                p.rules.push(if d {
                    rules::EFFECT_RATE
                } else {
                    rules::EFFECT_INSTANT
                });
                c
            }
        };
        return p;
    }
    if det {
        if !sw.sign_detrimental {
            p.change = Change::Open(
                "flag 0x4: the sign of its change is not established (--effect-sign-detrimental)"
                    .into(),
            );
            return p;
        }
        // `rules::EFFECT_SIGN_DETRIMENTAL`, within EF1's cases: an attribute
        // (part C: 5 to 4 for a magnitude 1). Rads and the odds rose under
        // the flag (their own rules above); other actor values are open.
        if !role.is_some_and(|r| Role::ATTRIBUTES.contains(&r)) {
            p.change = Change::Open(
                "flag 0x4 on an actor value other than an attribute: its sign is not covered by EF1 (health under --effect-layer-ef1)"
                    .into(),
            );
            return p;
        }
        // Not a floor: EF1's part A saw an attribute at 1 not fall under
        // the same entry, found after the data and not judged, so a fall
        // below 1 is left open rather than clamped.
        let before = w.runstate.avs.value(store, max, who, &av, &mut Used::new());
        match before {
            Ok(v) if v - x >= 1.0 => {}
            Ok(_) => {
                p.change = Change::Open(
                    "flag 0x4 taking an attribute below 1: EF1 saw an attribute at 1 not fall (a floor, found after the data, not judged)"
                        .into(),
                );
                return p;
            }
            Err(why) => {
                p.change = Change::Open(format!(
                    "flag 0x4 on an attribute whose value is not answered ({why}): whether it falls below 1 is not known"
                ));
                return p;
            }
        }
        p.rules.push(rules::EFFECT_SIGN_DETRIMENTAL);
        x = -x;
    }
    if how == How::Ability {
        // `rules::PERK_ABILITIES`: the modifier while the perk is held.
        p.rules.push(rules::PERK_ABILITIES);
        p.change = Change::Modifier(x);
        return p;
    }
    if how == How::Added {
        p.change = if constant.is_none() {
            Change::Open(match spell_type {
                _ if !sw.addspell_types => "how long the effects of an added spell last is not established (--effect-addspell-constant)".into(),
                Some(rec::spell_type::ABILITY) => "an ability added by AddSpell: EF1 reported it applies, not judged (--effect-addspell-ability)".into(),
                Some(k) => format!("AddSpell of a spell of type {k}: not covered by EF1"),
                None => "AddSpell of a spell without a type: not covered by EF1".into(),
            })
        } else if recover {
            Change::Modifier(x)
        } else {
            Change::Open("an added spell's entry without flag 0x2 is not modelled".into())
        };
        return p;
    }
    if p.end == End::Unknown {
        p.change =
            Change::Open("its duration's clock is not established (--effect-duration-real)".into());
        return p;
    }
    let layer = || sw.layer_of(p.av.as_deref().unwrap_or_default());
    p.change = match (recover, e.duration > 0) {
        (true, true) if sw.recover_modifier => {
            p.rules.push(rules::EFFECT_RECOVER_MODIFIER);
            Change::Modifier(x)
        }
        (true, true) => Change::Open(
            "flag 0x2: which layer it moves is not established (--effect-recover-modifier)".into(),
        ),
        (true, false) => Change::Open("flag 0x2 without a duration is not modelled".into()),
        (false, true) if !sw.rate => Change::Open(
            "a change over a duration without flag 0x2: its rate is not established (--effect-rate-per-second)".into(),
        ),
        (false, false) if !sw.instant => Change::Open(
            "a change without a duration: not established (--effect-instant)".into(),
        ),
        (false, d) => match layer() {
            None if sw.layer_ef1 => Change::Open(
                "EF1 measured the layer of health, action points and rads only (--effect-change-layer)".into(),
            ),
            None => Change::Open(
                "which layer the change uses is not established (--effect-change-layer)".into(),
            ),
            Some(l) => {
                p.rules.push(l.rule());
                if d {
                    p.rules.push(rules::EFFECT_RATE);
                    Change::Rate(x, l)
                } else {
                    p.rules.push(rules::EFFECT_INSTANT);
                    Change::Instant(x, l)
                }
            }
        },
    };
    p
}

/// The rules an application keeps when its change is left open after the
/// plan (stacking, order): those of its start and end.
const BEFORE_CHANGE: [&str; 6] = [
    rules::EFFECT_MODEL,
    rules::EFFECT_DURATION_REAL,
    rules::EFFECT_CONDITIONS_AT_START,
    rules::EFFECT_CONDITIONS_CONTINUOUS_EF1,
    rules::EFFECT_ADDSPELL_CONSTANT,
    rules::EFFECT_ADDSPELL_ABILITY,
];

fn changes(c: &Change) -> bool {
    matches!(
        c,
        Change::Modifier(_) | Change::Rate(..) | Change::Instant(..) | Change::Base(_)
    )
}

/// Applies a SPEL, ALCH or ENCH's effect list to `who`. Returns the number
/// of entries applied.
pub fn apply(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    source: &FormKey,
    how: How,
    eval: &mut Eval<'_>,
) -> usize {
    advance(w);
    reread(w, eval);
    let sk = bind::record_key(source);
    let Some((r, p)) = read(store, max, source) else {
        w.effects
            .count("applications\tthe source could not be read");
        return 0;
    };
    if !rec::EFFECT_HOLDERS.contains(&&r.signature) {
        w.effects
            .count("applications\tthe source is not a SPEL, ENCH or ALCH");
        return 0;
    }
    let list = match rec::effect_list(&r, store.order(), p) {
        Ok(l) => l,
        Err(_) => {
            w.effects
                .count("applications\tthe source's effect list could not be read");
            return 0;
        }
    };
    let t = now(w);
    let mut plans: Vec<Plan> = Vec::with_capacity(list.len());
    for e in &list {
        if how == How::Consume && w.perks.sw.on {
            // The consumer's magnitude and duration entry points
            // (`crate::perks`); with no entry on them the entry is as read.
            let (e2, open) = crate::perks::consumed_entry(store, max, w, who, e, eval);
            let mut x = plan(store, max, w, who, (&r, p), &e2, how, eval);
            if let Some(why) = open {
                if x.av.is_some() && !x.skip {
                    x.change = Change::Open(why);
                    x.sure = false;
                    x.cont = None;
                    x.rules.retain(|r| BEFORE_CHANGE.contains(r));
                }
            }
            plans.push(x);
        } else {
            plans.push(plan(store, max, w, who, (&r, p), e, how, eval));
        }
    }
    // Another actor than the player (`rules::EFFECT_OTHER_ACTORS`): held by
    // the measured preset, its applications open.
    if *who != Holder::Player && matches!(how, How::Consume | How::Cast | How::Added) {
        let held = w.preset.holds(rules::EFFECT_OTHER_ACTORS);
        for x in plans.iter_mut().filter(|x| !x.skip) {
            if held {
                x.why = Some(format!(
                    "an application to an actor other than the player: {}",
                    crate::preset::HELD
                ));
                x.sure = false;
                x.cont = None;
                if x.av.is_some() {
                    x.change = Change::Open(
                        "EF1 applied effects to the player only (effect_other_actors_v1, held)"
                            .into(),
                    );
                }
                x.rules.retain(|r| BEFORE_CHANGE.contains(r));
            } else {
                x.rules.push(rules::EFFECT_OTHER_ACTORS);
            }
        }
    }
    // The order within the list.
    let mut per_av: BTreeMap<String, usize> = BTreeMap::new();
    for x in plans.iter().filter(|x| !x.skip && changes(&x.change)) {
        if let Some(av) = &x.av {
            *per_av.entry(av.clone()).or_default() += 1;
        }
    }
    for x in plans.iter_mut().filter(|x| !x.skip && changes(&x.change)) {
        let shared = x.av.as_ref().is_some_and(|a| per_av[a] > 1);
        if shared {
            if w.effects.sw.order_record {
                x.rules.push(rules::EFFECT_ORDER_RECORD);
            } else {
                x.change = Change::Open(
                    "two entries of one list change the same actor value: the order is not established (--effect-order-record)".into(),
                );
                x.cont = None;
                x.rules.retain(|r| BEFORE_CHANGE.contains(r));
            }
        }
    }
    let mut n = 0;
    for mut x in plans {
        if x.skip {
            w.effects
                .count("entries\tskipped: their conditions are false");
            continue;
        }
        // Stacking.
        let live = |a: &Active| {
            !a.finished
                && a.who == *who
                && a.effect == x.effect
                && match a.end {
                    End::At(e) => e > t,
                    _ => true,
                }
        };
        let again = w.effects.active.iter().position(live);
        let same = w.effects.active.iter().any(|a| live(a) && a.source == sk);
        if let Some(i) = again {
            let sw = &w.effects.sw;
            let rule = if same {
                rules::EFFECT_STACK_ADD
            } else {
                rules::EFFECT_STACK_OTHER_SOURCE
            };
            let open = match sw.stack {
                Some(Stack::Add) => {
                    x.rules.push(rule);
                    None
                }
                Some(Stack::Refresh) => {
                    x.rules.push(rules::EFFECT_STACK_REFRESH);
                    let World {
                        effects, runstate, ..
                    } = &mut *w;
                    finish(&mut effects.active[i], &mut runstate.avs);
                    None
                }
                None if sw.stack_add && (same || sw.stack_other_source) => {
                    x.rules.push(rule);
                    None
                }
                None if sw.stack_add => Some(
                    "the same magic effect from another source while active: EF1 reported it adds, not judged (--effect-stack-other-source)",
                ),
                None => Some(
                    "the same magic effect again while active: stacking is not established (--effect-stack-add)",
                ),
            };
            if let (Some(why), true) = (open, x.av.is_some()) {
                x.change = Change::Open(why.into());
                x.cont = None;
                x.rules.retain(|r| BEFORE_CHANGE.contains(r));
            }
        }
        let avs = &mut w.runstate.avs;
        if let (Change::Base(v), Some(av)) = (&x.change, &x.av) {
            if *v < avs.modifier_of(who, av) {
                x.change =
                    Change::Open("a lowering smaller than the rise: not covered by EF1".into());
            }
        }
        let running = x.cont.as_ref().is_none_or(|(_, _, held)| *held);
        match (&x.change, &x.av) {
            (Change::Modifier(v), Some(av)) => avs.modify(who, av, *v),
            (Change::Instant(v, l), Some(av)) => apply_layer(avs, who, av, *v, *l),
            (Change::Base(_), Some(av)) => avs.clear_modifier(who, av),
            (Change::Open(_), Some(av)) => avs.open(who, av),
            _ => {}
        }
        let line = format!(
            "{} {} {sk}: {} on {}: {}{} ({})",
            who_text(avs, who),
            how.word(),
            x.effect,
            x.av.as_deref()
                .map_or("no actor value".into(), |k| av_text(avs, k)),
            change_text(&x.change),
            if running {
                ""
            } else {
                ", not running: its conditions are false"
            },
            x.rules.join(", ")
        );
        w.effects.lines.push((t, line));
        w.effects.count(match &x.change {
            Change::Open(why) => format!("entries\topen: {why}"),
            Change::Nothing => "entries\tapplied: no actor value changed".to_string(),
            c => format!(
                "entries\tapplied: {}",
                match c {
                    Change::Modifier(_) => "the modifier over the duration",
                    Change::Rate(..) => "a rate per second",
                    Change::Base(_) => "back to the base",
                    _ => "one change",
                }
            ),
        });
        for r in &x.rules {
            w.effects.using(r);
        }
        let finished = x.end == End::Now;
        w.effects.active.push(Active {
            who: who.clone(),
            source: sk.clone(),
            effect: x.effect,
            av: x.av,
            change: x.change,
            start: t,
            end: x.end,
            done: t,
            sure: x.sure,
            why: x.why,
            finished,
            rules: x.rules,
            conds: x.cont.map(|(c, _, _)| c),
            running,
        });
        n += 1;
    }
    n
}

/// Consuming an ingestible: its effect list, then its addiction (EF1's
/// odds, `rules::EFFECT_ADDICTION_ODDS_EF1`; or the refuted record chance,
/// `rules::EFFECT_ADDICTION_CHANCE`, kept for old runs).
pub fn consume(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    item: &FormKey,
    eval: &mut Eval<'_>,
) {
    w.effects.count("applications\tan ingestible consumed");
    // The odds before the dose (for the fit, pending).
    let odds = w.runstate.avs.roles.get(&Role::AddictionOdds).cloned();
    let before = match (&odds, w.effects.sw.addiction_fit) {
        (Some(k), Some(_)) => {
            advance(w);
            Some(w.runstate.avs.value(store, max, who, k, &mut Used::new()))
        }
        _ => None,
    };
    let from = w.effects.active.len();
    apply(store, max, w, who, item, How::Consume, eval);
    let Some((r, p)) = read(store, max, item) else {
        return;
    };
    let Ok(ing) = Ingestible::decode(&r, store.order(), p) else {
        w.effects
            .count("addiction\tthe ingestible's ENIT could not be read");
        return;
    };
    let Some(spell) = ing.addiction.clone() else {
        w.effects
            .count("addiction\tthe record names no addiction spell");
        return;
    };
    if w.effects.sw.addiction_odds {
        let ends: Vec<End> = w.effects.active[from..].iter().map(|a| a.end).collect();
        addiction_odds(store, max, w, who, item, &spell, &ends, before);
        return;
    }
    let chance = f64::from(ing.addiction_chance);
    if chance.is_nan() || chance <= 0.0 {
        w.effects
            .count("addiction\tthe record's chance is 0: no addiction");
        return;
    }
    let (hk, ik, spk) = (who.key(), bind::record_key(item), bind::record_key(&spell));
    let t = now(w);
    let Some(seed) = w.effects.sw.addiction_seed else {
        w.effects
            .spells
            .entry(hk)
            .or_default()
            .insert(spk, SpellState::Open(ADDICTION_OPEN));
        w.effects
            .count(format!("addiction\topen: {ADDICTION_OPEN}"));
        return;
    };
    let n = {
        let c = w.effects.draws.entry((hk.clone(), ik.clone())).or_default();
        *c += 1;
        *c
    };
    let roll = crate::invstore::draw(seed, &hk, &ik, n, "addiction") % 1_000_000;
    let hit = (roll as f64) / 1_000_000.0 < chance;
    w.effects.using(rules::EFFECT_ADDICTION_CHANCE);
    let avs = &w.runstate.avs;
    let line = format!(
        "{} consumes {ik}: addiction draw {n}: {} / 1000000 against the record's chance {chance}: {} ({})",
        who_text(avs, who),
        roll,
        if hit { "addicted" } else { "not addicted" },
        rules::EFFECT_ADDICTION_CHANCE
    );
    w.effects.lines.push((t, line));
    if hit {
        w.effects.count("addiction\tdrawn: addicted");
        add_spell(store, max, w, who, &spell, eval);
    } else {
        w.effects.count("addiction\tdrawn: not addicted");
    }
}

/// The reason an addiction gives without a seed.
pub const ADDICTION_OPEN: &str =
    "whether consuming addicts is drawn by a source not given (--effect-addiction-seed)";

/// The reason a dose's addiction gives under EF1's odds without the fit.
pub const ADDICTION_ODDS_OPEN: &str = "whether this dose addicts is not established: EF1 found the odds actor value governs it, by a law not yet judged (--effect-addiction-odds-fit, pending)";

/// A dose of an ingestible naming an addiction spell under
/// `rules::EFFECT_ADDICTION_ODDS_EF1`: `HasSpell` of the spell 0; whether
/// it addicts open (the spell's magic effects open, the count open at the
/// end of the item's effects), or drawn by the fit
/// (`rules::EFFECT_ADDICTION_ODDS_FIT`, pending) from the odds before the
/// dose.
#[allow(clippy::too_many_arguments)]
fn addiction_odds(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    item: &FormKey,
    spell: &FormKey,
    ends: &[End],
    before: Option<Result<f32, &'static str>>,
) {
    let (hk, ik, spk) = (who.key(), bind::record_key(item), bind::record_key(spell));
    let t = now(w);
    w.effects.using(rules::EFFECT_ADDICTION_ODDS_EF1);
    let held = w.effects.spells.entry(hk.clone()).or_default();
    if !matches!(held.get(&spk), Some(SpellState::Held)) {
        held.insert(spk.clone(), SpellState::Absent);
    }
    // The end of the item's effects: its last timed entry, or now.
    let end = if ends.contains(&End::Unknown) {
        None
    } else {
        Some(
            ends.iter()
                .filter_map(|e| match e {
                    End::At(x) => Some(*x),
                    _ => None,
                })
                .fold(t, f64::max),
        )
    };
    let entries: Vec<(String, Option<String>)> = read(store, max, spell)
        .and_then(|(r, p)| rec::effect_list(&r, store.order(), p).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.effect)
        .map(|k| {
            let av = magic_effect(store, max, &k)
                .ok()
                .and_then(|(m, _, _)| m.actor_value)
                .filter(|a| store.signature(a) == Some(*b"AVIF"))
                .map(|a| bind::record_key(&a));
            (bind::record_key(&k), av)
        })
        .collect();
    let count = w.runstate.avs.roles.get(&Role::AddictionCount).cloned();
    // Drawn by the fit, or open.
    let drawn = match (w.effects.sw.addiction_fit, before) {
        (Some(seed), Some(Ok(odds))) => {
            let already = w
                .effects
                .active
                .iter()
                .any(|a| !a.finished && a.who == *who && a.source == spk && a.sure);
            if already {
                w.effects
                    .count("addiction\tthe fit: already addicted, no draw");
                return;
            }
            let n = {
                let c = w.effects.draws.entry((hk.clone(), ik.clone())).or_default();
                *c += 1;
                *c
            };
            let roll = crate::invstore::draw(seed, &hk, &ik, n, "addiction-odds") % 1_000_000;
            let chance = (f64::from(odds) / 65.0).clamp(0.0, 1.0);
            let hit = (roll as f64) / 1_000_000.0 < chance;
            w.effects.using(rules::EFFECT_ADDICTION_ODDS_FIT);
            let line = format!(
                "{} consumes {ik}: addiction draw {n}: {roll} / 1000000 against odds {odds} / 65 = {chance}: {} ({})",
                who_text(&w.runstate.avs, who),
                if hit { "addicted" } else { "not addicted" },
                rules::EFFECT_ADDICTION_ODDS_FIT
            );
            w.effects.lines.push((t, line));
            w.effects.count(if hit {
                "addiction\tthe fit drew: addicted"
            } else {
                "addiction\tthe fit drew: not addicted"
            });
            Some(hit)
        }
        (Some(_), Some(Err(why))) => {
            w.effects.count(format!(
                "addiction\tthe fit: the odds before the dose are open: {why}"
            ));
            None
        }
        _ => None,
    };
    if drawn == Some(false) {
        return;
    }
    let sure = drawn == Some(true);
    let rule = if sure {
        rules::EFFECT_ADDICTION_ODDS_FIT
    } else {
        rules::EFFECT_ADDICTION_ODDS_EF1
    };
    for (effect, av) in entries {
        if let Some(av) = &av {
            w.runstate.avs.open(who, av);
        }
        w.effects.active.push(Active {
            who: who.clone(),
            source: spk.clone(),
            effect,
            av,
            change: Change::Open(if sure {
                "an addiction's entry: its change is not modelled".into()
            } else {
                ADDICTION_ODDS_OPEN.into()
            }),
            start: t,
            end: if sure { End::Never } else { End::Unknown },
            done: t,
            sure,
            why: (!sure).then(|| ADDICTION_ODDS_OPEN.to_string()),
            finished: false,
            rules: vec![rule],
            conds: None,
            running: true,
        });
    }
    if let Some(av) = count {
        let at = end.unwrap_or(t);
        w.effects.later.push(Later {
            at,
            who: who.clone(),
            av,
            add: sure.then_some(1.0),
            rule,
            done: false,
        });
    }
    let line = format!(
        "{} consumes {ik}: {} ({rule})",
        who_text(&w.runstate.avs, who),
        if sure {
            "addicted: the addiction spell's effects active, the count +1 at the end of the item's effects".to_string()
        } else {
            format!("addiction open: {ADDICTION_ODDS_OPEN}")
        }
    );
    w.effects.lines.push((t, line));
    if !sure {
        w.effects
            .count(format!("addiction\topen: {ADDICTION_ODDS_OPEN}"));
    }
}

/// `AddSpell` (and an addiction): the spell held, its list applied as an
/// added spell; under `rules::EFFECT_ADDSPELL_NONE_EF1` a plain or an
/// addiction spell applies nothing.
pub fn add_spell(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    spell: &FormKey,
    eval: &mut Eval<'_>,
) {
    let spk = bind::record_key(spell);
    w.effects
        .spells
        .entry(who.key())
        .or_default()
        .insert(spk.clone(), SpellState::Held);
    if w.effects.sw.addspell_types {
        let ty = read(store, max, spell).and_then(|(r, _)| rec::spell_type_word(&r));
        if matches!(
            ty,
            Some(rec::spell_type::PLAIN) | Some(rec::spell_type::ADDICTION)
        ) {
            w.effects.using(rules::EFFECT_ADDSPELL_NONE_EF1);
            w.effects
                .count("natives\tAddSpell of a plain or addiction spell: no entry applied");
            let t = now(w);
            let line = format!(
                "{}: AddSpell {spk} (type {}): none of its entries applies ({})",
                who_text(&w.runstate.avs, who),
                ty.unwrap_or_default(),
                rules::EFFECT_ADDSPELL_NONE_EF1
            );
            w.effects.lines.push((t, line));
            return;
        }
    }
    apply(store, max, w, who, spell, How::Added, eval);
}

/// `RemoveSpell` (`remove`) or `DispelSpell`: the spell's applications on
/// `who` ended; with `remove` the spell no longer held.
pub fn end_spell(w: &mut World, who: &Holder, spell: &str, remove: bool) {
    advance(w);
    if remove {
        w.effects
            .spells
            .entry(who.key())
            .or_default()
            .insert(spell.to_string(), SpellState::Removed);
    }
    let t = now(w);
    let World {
        effects, runstate, ..
    } = w;
    let mut n = 0;
    for a in effects
        .active
        .iter_mut()
        .filter(|a| !a.finished && a.who == *who && a.source == spell)
    {
        finish(a, &mut runstate.avs);
        n += 1;
    }
    effects.lines.push((
        t,
        format!(
            "{}: {} {spell}: {n} application(s) ended ({})",
            who_text(&runstate.avs, who),
            if remove { "RemoveSpell" } else { "DispelSpell" },
            rules::EFFECT_NATIVES
        ),
    ));
}

/// The spells and their magic effects an actor has at the start under
/// `rules::EFFECT_START_SPELL_LISTS`.
pub fn start_state(
    store: &Store,
    max: u64,
    player_base: Option<&FormKey>,
    who: &Holder,
) -> Result<StartState, &'static str> {
    let b = Budget::new(max);
    let base = match who {
        Holder::Player => player_base
            .cloned()
            .ok_or("the player's base is not named (--player-base)")?,
        Holder::Ref(k) => {
            if store.signature(k) != Some(*b"ACHR") {
                return Err("not a placed actor");
            }
            bind::base_of(store, k, &b)
                .ok()
                .flatten()
                .ok_or("the placed actor's base could not be read")?
        }
    };
    let (r, p) = read(store, max, &base).ok_or("the actor base could not be read")?;
    if r.signature != *b"NPC_" {
        return Err("the base is not an NPC_");
    }
    let level = ActorLevel::decode(&r, store.order(), p)
        .map_err(|_| "the actor base's ACBS could not be read")?;
    if r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
        return Err("a templated actor base: its spells are not read");
    }
    let mut spells =
        rec::spell_list(&r, store.order(), p).map_err(|_| "the base's SPLO could not be read")?;
    if let Some(race) = level.and_then(|l| l.race) {
        let (rr, rp) = read(store, max, &race).ok_or("the race could not be read")?;
        if rr.signature == *b"RACE" {
            spells.extend(
                rec::spell_list(&rr, store.order(), rp)
                    .map_err(|_| "the race's SPLO could not be read")?,
            );
        }
    }
    let mut out = StartState::default();
    for s in spells {
        let got = (|| {
            let (sr, sp) = read(store, max, &s).ok_or("a listed spell could not be read")?;
            if sr.signature != *b"SPEL" {
                return Err("a listed spell that is not a SPEL (a leveled list): not read");
            }
            let list = rec::effect_list(&sr, store.order(), sp)
                .map_err(|_| "a listed spell's effect list could not be read")?;
            let mut v = Vec::new();
            for e in list {
                let Some(ek) = e.effect else { continue };
                let cond = e.conditions.is_some()
                    || magic_effect(store, max, &ek).is_ok_and(|(m, _, _)| m.conditions.is_some());
                v.push((bind::record_key(&ek), cond));
            }
            Ok(v)
        })();
        out.spells.insert(bind::record_key(&s), got);
    }
    Ok(out)
}

fn start<'a>(
    store: &Store,
    max: u64,
    w: &'a mut World,
    who: &Holder,
) -> Result<&'a StartState, &'static str> {
    if !w.effects.sw.start_spell_lists {
        return Err(
            "the actor's spells and effects at the start are not in the model (--effect-start-spell-lists)",
        );
    }
    let hk = who.key();
    if !w.effects.starts.contains_key(&hk) {
        let pb = w.runstate.avs.player_base.clone();
        let got = start_state(store, max, pb.as_ref(), who);
        w.effects.starts.insert(hk.clone(), got);
    }
    w.effects.using(rules::EFFECT_START_SPELL_LISTS);
    w.effects.starts[&hk].as_ref().map_err(|e| *e)
}

/// Whether `who` has the magic effect `effect` (record key) active now.
pub fn has_magic_effect(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    effect: &str,
) -> Result<bool, &'static str> {
    advance(w);
    let t = now(w);
    let mut maybe = None;
    for a in w
        .effects
        .active
        .iter()
        .filter(|a| !a.finished && a.who == *who && a.effect == effect)
    {
        if !a.sure {
            maybe = Some(if a.why.as_deref() == Some(ADDICTION_ODDS_OPEN) {
                ADDICTION_ODDS_OPEN
            } else if a.why.is_some() {
                "an application of it to an actor other than the player (effect_other_actors_v1, held)"
            } else {
                "an application of it whose conditions are undetermined"
            });
            continue;
        }
        if a.conds.is_some() {
            maybe = Some("an application of it whose conditions decide whether it runs: HasMagicEffect on it is not covered by EF1");
            continue;
        }
        match a.end {
            End::At(e) if t < e => return Ok(true),
            End::Never => return Ok(true),
            End::Unknown => maybe = Some("an application of it whose end is not established"),
            _ => {}
        }
    }
    if let Some(m) = maybe {
        return Err(m);
    }
    let held = w
        .effects
        .spells
        .get(&who.key())
        .cloned()
        .unwrap_or_default();
    if w.preset.holds(rules::EFFECT_START_EFFECTS) {
        return Err(START_EFFECTS_HELD);
    }
    let got = start(store, max, w, who)?
        .has_effect(effect, |s| held.get(s) == Some(&SpellState::Removed));
    if got.is_ok() {
        w.effects.using(rules::EFFECT_START_EFFECTS);
    }
    got
}

/// Why `HasMagicEffect` of an effect the model did not apply is not
/// answered under the measured preset.
pub const START_EFFECTS_HELD: &str = "whether it is active from the start spells, or not at all, rests on effect_start_effects_v1, which the measured preset holds (--measured)";

/// Whether `who` has the spell `spell` (record key).
pub fn has_spell(
    store: &Store,
    max: u64,
    w: &mut World,
    who: &Holder,
    spell: &str,
) -> Result<bool, &'static str> {
    match w.effects.spells.get(&who.key()).and_then(|m| m.get(spell)) {
        Some(SpellState::Held) => return Ok(true),
        Some(SpellState::Removed) | Some(SpellState::Absent) => return Ok(false),
        Some(SpellState::Open(why)) => return Err(why),
        None => {}
    }
    Ok(start(store, max, w, who)?.spells.contains_key(spell))
}

/// Every switch of the model (`Switches::take`), with and without values.
pub const SWITCHES: [&str; 24] = [
    "--effects",
    "--effect-duration-real",
    "--effect-recover-modifier",
    "--effect-rate-per-second",
    "--effect-instant",
    "--effect-change-layer",
    "--effect-change-layer-for",
    "--effect-layer-ef1",
    "--effect-sign-detrimental",
    "--effect-stack",
    "--effect-stack-add",
    "--effect-stack-other-source",
    "--effect-order-record",
    "--effect-conditions-at-start",
    "--effect-conditions-continuous",
    "--effect-rads-cut-health",
    "--effect-addiction-seed",
    "--effect-addiction-odds",
    "--effect-addiction-odds-fit",
    "--effect-natives",
    "--effect-addspell-constant",
    "--effect-addspell-types",
    "--effect-addspell-ability",
    "--effect-start-spell-lists",
];

/// The natives the model observes or answers.
pub const NATIVES: [&str; 8] = [
    "actor.equipitem",
    "spell.cast",
    "spell.remotecast",
    "actor.addspell",
    "actor.removespell",
    "actor.dispelspell",
    "actor.hasmagiceffect",
    "actor.hasspell",
];

fn obj_holder(w: &World, v: Option<&Val>) -> Option<Holder> {
    match v {
        Some(Val::Object(o)) => crate::damage::holder(w, *o),
        _ => None,
    }
}

fn obj_key(w: &World, v: Option<&Val>) -> Option<FormKey> {
    crate::runstate::arg_key(v, w).and_then(|k| key_record(&k))
}

/// The natives under the model. The changing natives (consumption, casts,
/// `AddSpell`, `RemoveSpell`, `DispelSpell`) change the model and return
/// `None`, so the call is recorded as before; `HasMagicEffect` and
/// `HasSpell` are answered, or left to the other hosts when open.
pub fn native(
    store: &Store,
    max: u64,
    c: &NativeCall,
    w: &mut World,
    eval: &mut Eval<'_>,
) -> Option<Reply> {
    if !w.effects.sw.on {
        return None;
    }
    advance(w);
    reread(w, eval);
    let full = c.full_name();
    if !NATIVES.contains(&full.as_str()) {
        return None;
    }
    let natives = w.effects.sw.natives;
    let receiver = obj_holder(w, c.receiver.as_ref());
    match full.as_str() {
        "actor.equipitem" => {
            let item = obj_key(w, c.args.first())?;
            if store.signature(&item) != Some(*b"ALCH") {
                return None;
            }
            let Some(who) = receiver else {
                w.effects
                    .count("applications\ta consumer that is not a placed actor");
                return None;
            };
            consume(store, max, w, &who, &item, eval);
            None
        }
        "spell.cast" | "spell.remotecast" => {
            let Some(spell) = crate::runstate::receiver_key(c, w).and_then(|k| key_record(&k))
            else {
                w.effects.count("applications\ta cast of no record");
                return None;
            };
            let at = if full == "spell.cast" { 1 } else { 2 };
            match obj_holder(w, c.args.get(at)) {
                Some(who) => {
                    w.effects.count("applications\ta spell cast");
                    apply(store, max, w, &who, &spell, How::Cast, eval);
                }
                None => w.effects.count(
                    "applications\ta cast naming no target: where it lands is not established",
                ),
            }
            None
        }
        "actor.addspell" if natives => {
            let (Some(who), Some(spell)) = (receiver, obj_key(w, c.args.first())) else {
                return None;
            };
            w.effects.using(rules::EFFECT_NATIVES);
            w.effects.count("natives\tAddSpell");
            add_spell(store, max, w, &who, &spell, eval);
            None
        }
        "actor.removespell" | "actor.dispelspell" if natives => {
            let (Some(who), Some(spell)) = (receiver, obj_key(w, c.args.first())) else {
                return None;
            };
            w.effects.using(rules::EFFECT_NATIVES);
            let remove = full == "actor.removespell";
            w.effects.count(if remove {
                "natives\tRemoveSpell"
            } else {
                "natives\tDispelSpell"
            });
            end_spell(w, &who, &bind::record_key(&spell), remove);
            None
        }
        "actor.hasmagiceffect" | "actor.hasspell" if natives => {
            let (Some(who), Some(k)) = (receiver, obj_key(w, c.args.first())) else {
                return None;
            };
            let kk = bind::record_key(&k);
            let (name, got) = if full == "actor.hasmagiceffect" {
                ("HasMagicEffect", has_magic_effect(store, max, w, &who, &kk))
            } else {
                ("HasSpell", has_spell(store, max, w, &who, &kk))
            };
            match got {
                Ok(v) => {
                    w.effects.using(rules::EFFECT_NATIVES);
                    w.effects
                        .count(format!("natives\t{name} answered by the model: {v}"));
                    Some(Reply::Value(Val::Bool(v)))
                }
                Err(why) => {
                    w.effects
                        .count(format!("natives\t{name} not answered: {why}"));
                    None
                }
            }
        }
        _ => None,
    }
}

/// The rules the applications on one actor value of `who` rest on, in
/// order of first use (a debug aid for the timeline).
pub fn rules_on(w: &World, who: &Holder, av: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for a in w
        .effects
        .active
        .iter()
        .filter(|a| a.who == *who && a.av.as_deref() == Some(av))
    {
        for r in &a.rules {
            if !out.contains(r) {
                out.push(r);
            }
        }
    }
    out
}
