//! State the run keeps for records the data stores once (`spec/vm.md`, The
//! museum's order): the value of a global variable the run's scripts set,
//! the lock of a placed reference the run's scripts lock or unlock, and the
//! caller's item counts.
//!
//! Each behaviour is a pending rule behind its own switch, off by default:
//! `rules::GLOBAL_RUNTIME_VALUE` (`GlobalVariable.SetValue` changes the
//! value `GetValue` answers from then on; before it, the stored `FLTV` as
//! the data host reads it) and `rules::LOCK_STATE` (`ObjectReference.Lock`
//! changes the lock `IsLocked` answers; before it, whether the placed
//! reference stores a lock record), and `rules::GLOBAL_VALUE_UNDETERMINED`
//! (a `SetValue` whose value is undetermined leaves the global undetermined
//! for `GetValue` until a known value is set; without it `GetValue`
//! answers the stored `FLTV` again). The caller's `--assume-item-count`
//! answers `GetItemCount` of one item on one holder; it is an assumption,
//! not a reading. Nothing is measured in the running game.
use crate::{
    data::key_record,
    fight::Raised,
    host::{NativeCall, Reply},
    player, rules,
    world::{ObjId, Val, World},
    Vm,
};
use fo4_core::Budget;
use fo4_plugin::typed::Store;
use std::collections::BTreeMap;

/// The natives this module answers when a switch turns it on.
pub const NATIVES: [&str; 24] = [
    "globalvariable.setvalue",
    "globalvariable.getvalue",
    "objectreference.lock",
    "objectreference.islocked",
    "objectreference.blockactivation",
    "objectreference.isactivationblocked",
    "objectreference.getitemcount",
    "objectreference.getvalue",
    "objectreference.getbasevalue",
    "objectreference.setvalue",
    "objectreference.damagevalue",
    "objectreference.restorevalue",
    "objectreference.modvalue",
    "actor.getlevel",
    "game.rewardplayerxp",
    "actor.hasperk",
    "actor.addperk",
    "actor.removeperk",
    "actor.isinfaction",
    "actor.setfactionrank",
    "actor.removefromfaction",
    "actor.removefromallfactions",
    "actor.getfactionrank",
    "actorbase.getsex",
];

/// The run's held state (kept in [`World`]).
#[derive(Debug, Default)]
pub struct RunState {
    /// `rules::GLOBAL_RUNTIME_VALUE` (`quest_run --global-values`).
    pub globals: bool,
    /// `rules::GLOBAL_CONSTANT_REFUSED_AL1` (`quest_run
    /// --global-constant-refused`): a `SetValue` on a constant global
    /// (record flag [`CONSTANT_GLOBAL`]) changes nothing.
    pub constant_refused: bool,
    /// `rules::GLOBAL_VALUE_UNDETERMINED` (`quest_run
    /// --global-value-undetermined`, with `globals`).
    pub undetermined_values: bool,
    /// Globals a `SetValue` left undetermined under that reading, by
    /// record key.
    pub open_values: std::collections::BTreeSet<String>,
    /// `rules::LOCK_STATE` (`quest_run --lock-state`).
    pub locks: bool,
    /// `rules::ACTIVATION_BLOCKED_STATE` (`quest_run --activation-state`).
    pub activation: bool,
    /// The run's `BlockActivation` first arguments, by the reference's
    /// record key; `None` when the last one was undetermined.
    pub blocked: BTreeMap<String, Option<bool>>,
    /// `rules::LOCK_STATE_EVENT` (`quest_run --lock-events`): the caller's
    /// unlock raises `OnLockStateChanged` on the reference's receivers.
    pub lock_events: bool,
    /// Values the run's `SetValue` gave, by the global's record key.
    pub values: BTreeMap<String, f32>,
    /// Locks the run's `Lock` gave, by the reference's record key.
    pub locked: BTreeMap<String, bool>,
    /// References whose last `Lock` had an undetermined argument: their
    /// lock is undetermined until a determined one.
    pub open_locks: std::collections::BTreeSet<String>,
    /// (actor, faction) whose last `SetFactionRank` had an undetermined
    /// rank: membership undetermined until a determined change.
    pub open_factions: std::collections::BTreeSet<(String, String)>,
    /// The caller's item counts: (holder key or `player`, item key) to the
    /// count (`quest_run --assume-item-count`).
    pub item_counts: BTreeMap<(String, String), i32>,
    /// `rules::LOCK_STATE_EVENT_SCRIPT` (`quest_run --lock-events-script`,
    /// with `locks`): a script's `Lock` that changes the held lock raises
    /// `OnLockStateChanged` after the call.
    pub lock_events_script: bool,
    /// References whose held lock a script changed, waiting for their
    /// event (`deliver_lock_changes`).
    pub lock_changed: Vec<ObjId>,
    /// `rules::TERMINAL_FRAGMENT` (`quest_run --terminal-fragments`).
    pub terminals: bool,
    /// `rules::PERK_BASE_LIST` (`quest_run --perks-base`).
    pub perks: bool,
    /// Perks the run's `AddPerk` (true) and `RemovePerk` (false) gave the
    /// player, by the perk's record key.
    pub player_perks: BTreeMap<String, bool>,
    /// `rules::FACTION_BASE_LIST` (`quest_run --factions-base`).
    pub factions: bool,
    /// Faction changes the run's `SetFactionRank` (true),
    /// `RemoveFromFaction` (false) made: (actor key or `player`, faction
    /// key) to membership.
    pub faction_changes: BTreeMap<(String, String), bool>,
    /// Actors the run's `RemoveFromAllFactions` emptied (keys or `player`).
    pub factions_emptied: std::collections::BTreeSet<String>,
    /// The ranks the run's `SetFactionRank` gave (actor key or `player`,
    /// faction key), kept with `factions`.
    pub faction_ranks: BTreeMap<(String, String), i32>,
    /// `rules::FACTION_RANK_NATIVE` (`quest_run --faction-ranks`, with
    /// `factions`).
    pub faction_rank_native: bool,
    /// `rules::FACTION_RANK_NOT_MEMBER_C1` (`--faction-rank-not-member`,
    /// with `faction_rank_native`): -2 for a faction the base does not list
    /// and the run did not change.
    pub rank_not_member: bool,
    /// `rules::BASE_SEX_NATIVE` (`quest_run --base-sex`).
    pub base_sex: bool,
    /// `rules::PERK_ACTOR_BASE_LIST` (`quest_run --perks-actors`, with
    /// `perks`).
    pub perks_actors: bool,
    /// Actors other than the player whose perks the run's `AddPerk` or
    /// `RemovePerk` changed (keys), kept with `perks`.
    pub actor_perks_changed: std::collections::BTreeSet<String>,
    /// The caller's actor values: (holder key or `player`, actor value
    /// key) to the value (`quest_run --assume-actor-value`).
    pub actor_values: BTreeMap<(String, String), f32>,
    /// The actor-value store (`crate::avstore`, `quest_run
    /// --actor-values`): off by default.
    pub avs: crate::avstore::ActorValues,
    /// The inventory readings and the filters they keep
    /// (`crate::inventory`).
    pub inventory: crate::inventory::Inventory,
    /// The inventory model (`crate::invstore`, `quest_run
    /// --inventories`): off by default.
    pub items: crate::invstore::Inventories,
    /// The model's changes waiting for their events
    /// (`crate::invstore_run::deliver`).
    pub item_changes: Vec<crate::invstore_run::Change>,
    /// The container and location change readings (`crate::chain`).
    pub chain: crate::chain::Switches,
    /// (real-time second, what happened), in order.
    pub log: Vec<(f64, String)>,
    pub counts: BTreeMap<String, u64>,
    /// Rules relied on inside a native call, taken by the host after it.
    pub used: Vec<&'static str>,
}
impl RunState {
    pub fn count(&mut self, k: impl Into<String>) {
        *self.counts.entry(k.into()).or_default() += 1;
    }
    pub(crate) fn using(&mut self, r: &'static str) {
        if !self.used.contains(&r) {
            self.used.push(r);
        }
    }
    /// Whether anything here is on.
    pub fn any(&self) -> bool {
        self.globals
            || self.constant_refused
            || self.locks
            || self.activation
            || !self.item_counts.is_empty()
            || self.perks
            || self.factions
            || self.base_sex
            || !self.actor_values.is_empty()
            || self.avs.on
            || self.items.on
            || self.inventory.any()
            || self.chain.any()
    }
}

/// The record flag of a constant global (UESP, Skyrim Mod:Mod File Format,
/// record header flags: 0x40 on a GLOB; AL1 read it so on the game's
/// epic-chance globals).
pub const CONSTANT_GLOBAL: u32 = 0x40;

/// Whether a native's receiver is a global whose winning record carries
/// [`CONSTANT_GLOBAL`]; `None` when it is not a global record.
fn constant_global(store: &Store, max: u64, c: &NativeCall, w: &World) -> Option<bool> {
    let k = key_record(&receiver_key(c, w)?)?;
    if store.signature(&k) != Some(*b"GLOB") {
        return None;
    }
    let r = store.raw(&k, &Budget::new(max)).ok()??;
    Some(r.flags & CONSTANT_GLOBAL != 0)
}

/// The receiver's record key, `player` for the player's handle.
pub(crate) fn receiver_key(c: &NativeCall, w: &World) -> Option<String> {
    let Some(Val::Object(o)) = &c.receiver else {
        return None;
    };
    if w.player == Some(*o) {
        return Some("player".into());
    }
    w.objects.get(*o)?.key.clone()
}

pub(crate) fn arg_key(v: Option<&Val>, w: &World) -> Option<String> {
    match v {
        Some(Val::Object(o)) => w.objects.get(*o)?.key.clone(),
        _ => None,
    }
}

/// Whether a placed reference's winning record stores a lock record
/// (`XLOC`); `None` when the record cannot be read.
fn stores_lock(store: &Store, max: u64, key: &str) -> Option<bool> {
    let k = key_record(key)?;
    let r = store.raw(&k, &Budget::new(max)).ok()??;
    Some(r.subrecords.iter().any(|s| s.signature == *b"XLOC"))
}

/// Answers the natives this module holds state for; `None` leaves the call
/// to the other hosts, as before.
pub fn native(store: &Store, max: u64, c: &NativeCall, w: &mut World) -> Option<Reply> {
    let full = c.full_name();
    if crate::inventory::NATIVES.contains(&full.as_str()) {
        return crate::inventory::native(c, w);
    }
    if full == crate::chain::IS_CHILD {
        return crate::chain::native(store, max, c, w);
    }
    if w.runstate.items.on && crate::invstore_run::NATIVES.contains(&full.as_str()) {
        return crate::invstore_run::native(store, max, c, w);
    }
    if !NATIVES.contains(&full.as_str()) || !w.runstate.any() {
        return None;
    }
    let now = w.now[crate::world::Clock::Real as usize];
    // A constant global refuses a script's SetValue: its value stays
    // (`vm_global_constant_set_refused_al1_v1`).
    if full == "globalvariable.setvalue"
        && w.runstate.constant_refused
        && constant_global(store, max, c, w) == Some(true)
    {
        w.runstate.using(rules::GLOBAL_CONSTANT_REFUSED_AL1);
        let k = receiver_key(c, w).unwrap_or_default();
        w.runstate.log.push((
            now,
            format!("global {k} is constant: SetValue refused, its value unchanged"),
        ));
        w.runstate
            .count("global values\tSetValue on a constant global refused (value unchanged)");
        return Some(Reply::Value(Val::None));
    }
    match full.as_str() {
        "globalvariable.setvalue" if w.runstate.globals => {
            w.runstate.using(rules::GLOBAL_RUNTIME_VALUE);
            let Some(k) = receiver_key(c, w) else {
                w.runstate
                    .count("global values\tset on no record: recorded");
                return None;
            };
            let v = match c.args.first() {
                Some(Val::Float(f)) => *f,
                Some(Val::Int(i)) => *i as f32,
                _ => {
                    // An undetermined value: the run's value is dropped
                    // (and, under the undetermined reading, the global
                    // answers undetermined until a known value is set).
                    w.runstate.values.remove(&k);
                    w.runstate
                        .count("global values\tset to an undetermined value");
                    if w.runstate.undetermined_values {
                        w.runstate.using(rules::GLOBAL_VALUE_UNDETERMINED);
                        w.runstate.open_values.insert(k.clone());
                        w.runstate
                            .log
                            .push((now, format!("global {k} set to an undetermined value")));
                    }
                    return None;
                }
            };
            w.runstate.open_values.remove(&k);
            w.runstate.values.insert(k.clone(), v);
            w.runstate.log.push((now, format!("global {k} set to {v}")));
            w.runstate.count("global values\tset");
            Some(Reply::Value(Val::None))
        }
        "globalvariable.getvalue" if w.runstate.globals => {
            let k = receiver_key(c, w)?;
            if w.runstate.undetermined_values && w.runstate.open_values.contains(&k) {
                w.runstate.using(rules::GLOBAL_RUNTIME_VALUE);
                w.runstate.using(rules::GLOBAL_VALUE_UNDETERMINED);
                w.runstate
                    .count("global values\tanswered undetermined (set to an undetermined value)");
                return Some(Reply::Undetermined);
            }
            let v = *w.runstate.values.get(&k)?;
            w.runstate.using(rules::GLOBAL_RUNTIME_VALUE);
            w.runstate.count("global values\tanswered from the run");
            Some(Reply::Value(Val::Float(v)))
        }
        "objectreference.lock" if w.runstate.locks => {
            w.runstate.using(rules::LOCK_STATE);
            let Some(k) = receiver_key(c, w) else {
                w.runstate.count("locks\tlock on no record: recorded");
                return None;
            };
            let Some(Val::Bool(lock)) = c.args.first() else {
                w.runstate.locked.remove(&k);
                w.runstate.open_locks.insert(k);
                w.runstate.count("locks\tan undetermined lock");
                return None;
            };
            w.runstate.open_locks.remove(&k);
            if w.runstate.lock_events_script {
                let before = match w.runstate.locked.get(&k) {
                    Some(v) => Some(*v),
                    None => stores_lock(store, max, &k),
                };
                if before != Some(*lock) {
                    if let Some(Val::Object(o)) = &c.receiver {
                        w.runstate.using(rules::LOCK_STATE_EVENT_SCRIPT);
                        w.runstate.lock_changed.push(*o);
                        w.runstate
                            .count("locks\ta script's lock change waits for its event");
                    }
                }
            }
            w.runstate.locked.insert(k.clone(), *lock);
            w.runstate.log.push((
                now,
                format!("{} {k}", if *lock { "locked" } else { "unlocked" }),
            ));
            w.runstate.count(format!(
                "locks\t{}",
                if *lock { "locked" } else { "unlocked" }
            ));
            Some(Reply::Value(Val::None))
        }
        "objectreference.blockactivation" if w.runstate.activation => {
            w.runstate.using(rules::ACTIVATION_BLOCKED_STATE);
            let Some(k) = receiver_key(c, w) else {
                w.runstate
                    .count("activation\tblocked on no record: recorded");
                return None;
            };
            let v = match c.args.first() {
                Some(Val::Bool(b)) => Some(*b),
                _ => None,
            };
            w.runstate.blocked.insert(k, v);
            w.runstate.count(match v {
                Some(true) => "activation\tblocked",
                Some(false) => "activation\tunblocked",
                None => "activation\tan undetermined block",
            });
            None
        }
        "objectreference.isactivationblocked" if w.runstate.activation => {
            let k = receiver_key(c, w)?;
            let v = match w.runstate.blocked.get(&k) {
                Some(None) => {
                    w.runstate.count(
                        "activation\tIsActivationBlocked not answered: the last block was undetermined",
                    );
                    return None;
                }
                Some(Some(v)) => *v,
                None => false,
            };
            w.runstate.using(rules::ACTIVATION_BLOCKED_STATE);
            w.runstate.count(format!("activation\tanswered {v}"));
            Some(Reply::Value(Val::Bool(v)))
        }
        "objectreference.islocked" if w.runstate.locks => {
            let k = receiver_key(c, w)?;
            if w.runstate.open_locks.contains(&k) {
                w.runstate
                    .count("locks\tIsLocked not answered: the last lock was undetermined");
                return None;
            }
            let v = match w.runstate.locked.get(&k) {
                Some(v) => *v,
                None => stores_lock(store, max, &k)?,
            };
            w.runstate.using(rules::LOCK_STATE);
            w.runstate.count(format!("locks\tanswered {v}"));
            Some(Reply::Value(Val::Bool(v)))
        }
        "objectreference.getvalue" if !w.runstate.actor_values.is_empty() || w.runstate.avs.on => {
            let (holder, av) = av_parties(c, w)?;
            if let Some(v) = w.runstate.actor_values.get(&(holder.clone(), av.clone())) {
                let v = *v;
                w.runstate
                    .count("actor values\tanswered from the caller's assumption");
                return Some(Reply::Value(Val::Float(v)));
            }
            av_native(store, max, &full, holder, av, c, w)
        }
        "objectreference.getbasevalue"
        | "objectreference.setvalue"
        | "objectreference.damagevalue"
        | "objectreference.restorevalue"
        | "objectreference.modvalue"
            if w.runstate.avs.on =>
        {
            let (holder, av) = av_parties(c, w)?;
            av_native(store, max, &full, holder, av, c, w)
        }
        "game.rewardplayerxp" if w.runstate.avs.on => {
            // `Game.RewardPlayerXP(int, bool abDirect)` (av_reward_xp_av1_v1).
            let n = match c.args.first() {
                Some(Val::Int(i)) => Some(f64::from(*i)),
                Some(Val::Float(f)) => Some(f64::from(*f)),
                _ => None,
            };
            let direct = match c.args.get(1) {
                Some(Val::Bool(b)) => Some(*b),
                None => Some(false),
                _ => None,
            };
            let (Some(n), Some(direct)) = (n, direct) else {
                w.runstate.avs.open_xp();
                w.runstate.count(
                    "actor values\tRewardPlayerXP with an undetermined argument: the XP and the level are open",
                );
                return None;
            };
            let mut used = crate::avstore::Used::new();
            let got = w.runstate.avs.reward(store, max, n, direct, &mut used);
            for u in used {
                w.runstate.using(u);
            }
            match got {
                Ok(_) => {
                    // Under the measured preset the reward rests on
                    // av_reward_xp_av1_v1 and the curve alone (measured).
                    if !w.preset.holds(rules::AV_NATIVES) {
                        w.runstate.using(rules::AV_NATIVES);
                    }
                    w.runstate
                        .count("actor values\tRewardPlayerXP held by the store");
                    Some(Reply::Value(Val::None))
                }
                Err(why) => {
                    w.runstate.count(format!(
                        "actor values\tRewardPlayerXP: the XP and the level are open: {why}"
                    ));
                    None
                }
            }
        }
        "actor.getlevel" if w.runstate.avs.on && w.preset.holds(rules::AV_NATIVES) => {
            w.runstate
                .count("actor values\tGetLevel not answered: the measured preset holds av_natives_store_v1");
            None
        }
        "actor.getlevel" if w.runstate.avs.on => {
            let Some(who) = receiver_key(c, w)
                .as_deref()
                .and_then(crate::avstore::Holder::of_key)
            else {
                w.runstate.count(
                    "actor values\tGetLevel not answered: the receiver is not a known reference",
                );
                return None;
            };
            let mut used = crate::avstore::Used::new();
            let got = w.runstate.avs.level(store, max, &who, &mut used);
            for u in used {
                w.runstate.using(u);
            }
            match got {
                Ok(n) => {
                    w.runstate.using(rules::AV_NATIVES);
                    w.runstate
                        .count("actor values\tGetLevel answered from the store");
                    Some(Reply::Value(Val::Int(n)))
                }
                Err(why) => {
                    w.runstate
                        .count(format!("actor values\tGetLevel not answered: {why}"));
                    None
                }
            }
        }
        "actor.hasperk" if w.runstate.perks => {
            let who = receiver_key(c, w)?;
            if who != "player" {
                if !w.runstate.perks_actors {
                    return None;
                }
                let perk = arg_key(c.args.first(), w)?;
                if w.runstate.actor_perks_changed.contains(&who) {
                    w.runstate.count(
                        "perks\tHasPerk on an actor not answered: the run changed its perks",
                    );
                    return None;
                }
                let k = key_record(&who)?;
                let base = crate::bind::base_of(store, &k, &Budget::new(max)).ok()??;
                return match crate::condstate::perks(store, max, &base) {
                    Ok(list) => {
                        w.runstate.using(rules::PERK_ACTOR_BASE_LIST);
                        w.runstate
                            .count("perks\tHasPerk on an actor answered from its base record");
                        Some(Reply::Value(Val::Bool(list.contains(&perk))))
                    }
                    Err(why) => {
                        w.runstate
                            .count(format!("perks\tHasPerk on an actor not answered: {why}"));
                        None
                    }
                };
            }
            let perk = arg_key(c.args.first(), w)?;
            if let Some(v) = w.runstate.player_perks.get(&perk) {
                let v = *v;
                w.runstate.using(rules::PERK_BASE_LIST);
                w.runstate
                    .count("perks\tanswered from the run's AddPerk or RemovePerk");
                return Some(Reply::Value(Val::Bool(v)));
            }
            let base = w.player_base_object.clone()?;
            let listed = base_perks(store, max, &base)?;
            w.runstate.using(rules::PERK_BASE_LIST);
            w.runstate
                .count("perks\tanswered from the player's base record");
            Some(Reply::Value(Val::Bool(listed.contains(&perk))))
        }
        "actor.addperk" | "actor.removeperk" if w.runstate.perks => {
            match receiver_key(c, w) {
                Some(k) if k == "player" => {}
                Some(k) => {
                    // Not answered, as before; kept so that the actor's
                    // base list no longer answers for it.
                    w.runstate.actor_perks_changed.insert(k);
                    return None;
                }
                None => return None,
            }
            let perk = arg_key(c.args.first(), w)?;
            let add = full == "actor.addperk";
            w.runstate.using(rules::PERK_BASE_LIST);
            w.runstate.player_perks.insert(perk.clone(), add);
            w.runstate.log.push((
                now,
                format!("{} {perk}", if add { "perk added" } else { "perk removed" }),
            ));
            w.runstate.count(format!(
                "perks\t{} on the player",
                if add { "added" } else { "removed" }
            ));
            Some(Reply::Value(Val::None))
        }
        "actor.isinfaction" if w.runstate.factions => {
            let actor = receiver_key(c, w)?;
            let faction = arg_key(c.args.first(), w)?;
            if w.runstate
                .open_factions
                .contains(&(actor.clone(), faction.clone()))
            {
                w.runstate
                    .count("factions\tIsInFaction not answered: an undetermined rank");
                return None;
            }
            if let Some(v) = w
                .runstate
                .faction_changes
                .get(&(actor.clone(), faction.clone()))
            {
                let v = *v;
                w.runstate.using(rules::FACTION_BASE_LIST);
                w.runstate
                    .count("factions\tanswered from the run's faction changes");
                return Some(Reply::Value(Val::Bool(v)));
            }
            if w.runstate.factions_emptied.contains(&actor) {
                w.runstate.using(rules::FACTION_BASE_LIST);
                w.runstate
                    .count("factions\tanswered from the run's RemoveFromAllFactions");
                return Some(Reply::Value(Val::Bool(false)));
            }
            let base = if actor == "player" {
                w.player_base_object.clone()?
            } else {
                let k = key_record(&actor)?;
                crate::bind::base_of(store, &k, &Budget::new(max)).ok()??
            };
            let Some(listed) = base_factions(store, max, &base) else {
                w.runstate.count(
                    "factions\tnot answered: the base is a template's or its list is not read",
                );
                return None;
            };
            w.runstate.using(rules::FACTION_BASE_LIST);
            w.runstate
                .count("factions\tanswered from the actor's base record");
            Some(Reply::Value(Val::Bool(listed.contains(&faction))))
        }
        "actor.setfactionrank" | "actor.removefromfaction" if w.runstate.factions => {
            let actor = receiver_key(c, w)?;
            let faction = arg_key(c.args.first(), w)?;
            let member = match full.as_str() {
                "actor.removefromfaction" => false,
                _ => match c.args.get(1) {
                    Some(Val::Int(r)) => *r >= 0,
                    _ => {
                        // An undetermined rank: membership is undetermined
                        // from here, not the earlier change's.
                        let pair = (actor, faction);
                        w.runstate.faction_changes.remove(&pair);
                        w.runstate.open_factions.insert(pair);
                        w.runstate
                            .count("factions\tan undetermined rank: membership undetermined");
                        return None;
                    }
                },
            };
            w.runstate
                .open_factions
                .remove(&(actor.clone(), faction.clone()));
            match (member, c.args.get(1)) {
                (true, Some(Val::Int(r))) if full == "actor.setfactionrank" => {
                    w.runstate
                        .faction_ranks
                        .insert((actor.clone(), faction.clone()), *r);
                }
                _ => {
                    w.runstate
                        .faction_ranks
                        .remove(&(actor.clone(), faction.clone()));
                }
            }
            w.runstate.using(rules::FACTION_BASE_LIST);
            w.runstate
                .faction_changes
                .insert((actor.clone(), faction.clone()), member);
            w.runstate.log.push((
                now,
                format!(
                    "{actor} {} {faction}",
                    if member { "joins" } else { "leaves" }
                ),
            ));
            w.runstate.count(format!(
                "factions\t{} by the run",
                if member { "joined" } else { "left" }
            ));
            Some(Reply::Value(Val::None))
        }
        "actor.removefromallfactions" if w.runstate.factions => {
            let actor = receiver_key(c, w)?;
            w.runstate.using(rules::FACTION_BASE_LIST);
            w.runstate.faction_changes.retain(|(a, _), _| *a != actor);
            w.runstate.faction_ranks.retain(|(a, _), _| *a != actor);
            w.runstate.open_factions.retain(|(a, _)| *a != actor);
            w.runstate.factions_emptied.insert(actor);
            w.runstate.count("factions\tall left by the run");
            Some(Reply::Value(Val::None))
        }
        "actor.getfactionrank" if w.runstate.factions && w.runstate.faction_rank_native => {
            let actor = receiver_key(c, w)?;
            let faction = arg_key(c.args.first(), w)?;
            let pair = (actor.clone(), faction.clone());
            if w.runstate.open_factions.contains(&pair) {
                w.runstate
                    .count("factions\tGetFactionRank not answered: an undetermined rank");
                return None;
            }
            let mut from_records = false;
            let rank = if let Some(member) = w.runstate.faction_changes.get(&pair) {
                match (member, w.runstate.faction_ranks.get(&pair)) {
                    (true, Some(r)) => Some(*r),
                    _ => None,
                }
            } else if w.runstate.factions_emptied.contains(&actor) {
                None
            } else {
                from_records = true;
                let base = if actor == "player" {
                    w.player_base_object.clone()?
                } else {
                    let k = key_record(&actor)?;
                    crate::bind::base_of(store, &k, &Budget::new(max)).ok()??
                };
                match crate::condstate::faction_ranks(store, max, &base) {
                    Ok(m) => m.get(&faction).copied(),
                    Err(why) => {
                        w.runstate
                            .count(format!("factions\tGetFactionRank not answered: {why}"));
                        return None;
                    }
                }
            };
            let rank = match rank {
                None if from_records && w.runstate.rank_not_member => {
                    w.runstate.using(rules::FACTION_RANK_NOT_MEMBER_C1);
                    w.runstate
                        .count("factions\tGetFactionRank answered -2: not listed (C1)");
                    Some(-2)
                }
                r => r,
            };
            let Some(r) = rank else {
                w.runstate.count(
                    "factions\tGetFactionRank not answered: not in the faction (the value for no membership is not established)",
                );
                return None;
            };
            w.runstate.using(rules::FACTION_RANK_NATIVE);
            w.runstate.count("factions\tGetFactionRank answered");
            Some(Reply::Value(Val::Int(r)))
        }
        "actorbase.getsex" if w.runstate.base_sex => {
            let base = receiver_key(c, w).as_deref().and_then(key_record)?;
            if w.player_base_object.as_ref() == Some(&base) {
                // The player's sex is the caller's (vm_player_base_object_v1).
                return None;
            }
            match crate::condstate::sex(store, max, &base) {
                Ok(n) => {
                    w.runstate.using(rules::BASE_SEX_NATIVE);
                    w.runstate
                        .count("actor bases\tGetSex answered from ACBS bit 0");
                    Some(Reply::Value(Val::Int(n as i32)))
                }
                Err(why) => {
                    w.runstate
                        .count(format!("actor bases\tGetSex not answered: {why}"));
                    None
                }
            }
        }
        "objectreference.getitemcount" => {
            let holder = receiver_key(c, w)?;
            let item = arg_key(c.args.first(), w)?;
            let n = *w.runstate.item_counts.get(&(holder, item))?;
            w.runstate
                .count("item counts\tanswered from the caller's assumption");
            Some(Reply::Value(Val::Int(n)))
        }
        _ => None,
    }
}

/// The actor-value natives answered from the store
/// (`rules::AV_NATIVES`); `None` leaves the call to the other hosts, as
/// before.
/// The holder and actor value of an actor-value native, counting why a
/// call names none (an undetermined or unbound receiver or argument).
fn av_parties(c: &NativeCall, w: &mut World) -> Option<(String, String)> {
    let holder = receiver_key(c, w);
    let av = arg_key(c.args.first(), w);
    match (holder, av) {
        (Some(h), Some(a)) => Some((h, a)),
        (None, _) => {
            w.runstate
                .count("actor values\tnot answered: the receiver is not a known reference");
            None
        }
        (_, None) => {
            w.runstate.count(
                "actor values\tnot answered: the actor value argument is not a known record",
            );
            None
        }
    }
}

fn av_native(
    store: &Store,
    max: u64,
    full: &str,
    holder: String,
    av: String,
    c: &NativeCall,
    w: &mut World,
) -> Option<Reply> {
    use crate::avstore::Holder;
    if !w.runstate.avs.on {
        return None;
    }
    let who = Holder::of_key(&holder)?;
    if w.preset.holds(rules::AV_NATIVES) {
        // The measured preset holds the natives' answers from the store:
        // a read is not answered, a change leaves the value open.
        let s = &mut w.runstate;
        if matches!(
            full,
            "objectreference.getvalue" | "objectreference.getbasevalue"
        ) {
            s.count("actor values	not answered: the measured preset holds av_natives_store_v1");
        } else {
            if s.avs.is_xp(&who, &av) {
                s.avs.open_xp();
            } else {
                s.avs.open(&who, &av);
            }
            s.count("actor values	a change left the value open: the measured preset holds av_natives_store_v1");
        }
        return None;
    }
    let s = &mut w.runstate;
    let mut used = crate::avstore::Used::new();
    let amount = match c.args.get(1) {
        Some(Val::Float(f)) => Some(*f),
        Some(Val::Int(i)) => Some(*i as f32),
        _ => None,
    };
    let reply = match full {
        "objectreference.getvalue" | "objectreference.getbasevalue" => {
            let got = if full == "objectreference.getvalue" {
                s.avs.value(store, max, &who, &av, &mut used)
            } else {
                s.avs.base_value(store, max, &who, &av, &mut used)
            };
            match got {
                Ok(v) => {
                    s.count("actor values\tanswered from the store");
                    Some(Reply::Value(Val::Float(v)))
                }
                Err(why) => {
                    s.count(format!("actor values\tnot answered: {why}"));
                    None
                }
            }
        }
        _ if s.avs.is_xp(&who, &av) => {
            // AV1 measured the XP from the console's modav and from rewards,
            // not a script's change of the XP actor value.
            s.avs.open_xp();
            s.count("actor values\ta script change of the player's XP actor value: the XP and the level are open");
            return None;
        }
        _ => {
            let Some(x) = amount.filter(|x| x.is_finite()) else {
                s.avs.open(&who, &av);
                s.count("actor values\ta change with an undetermined amount: the value is open");
                return None;
            };
            match full {
                "objectreference.setvalue" => s.avs.set_base(&who, &av, x),
                "objectreference.damagevalue" => s.avs.damage(&who, &av, x),
                "objectreference.modvalue" => s.avs.modify(&who, &av, x),
                _ => s.avs.restore(&who, &av, x),
            }
            used.insert(rules::AV_VALUE_LAYERS);
            s.count(format!(
                "actor values\t{} held by the store",
                full.trim_start_matches("objectreference.")
            ));
            Some(Reply::Value(Val::None))
        }
    };
    if reply.is_some() {
        used.insert(rules::AV_NATIVES);
    }
    for u in used {
        s.using(u);
    }
    reply
}

/// The perks an actor base record lists (`PRKR`: a perk FormID, then a
/// rank byte), as record keys; `None` when the record cannot be read or a
/// `PRKR` is not 5 bytes.
fn base_perks(store: &Store, max: u64, base: &fo4_plugin::FormKey) -> Option<Vec<String>> {
    let (r, plugin) = store.raw_with_plugin(base, &Budget::new(max)).ok()??;
    let mut out = Vec::new();
    for s in r.subrecords.iter().filter(|s| s.signature == *b"PRKR") {
        let d = r.data(s);
        if d.len() != 5 {
            return None;
        }
        let id = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        if let Some(k) = store
            .order()
            .remap(plugin, id, &r.source.file, s.offset)
            .ok()
            .flatten()
        {
            out.push(crate::bind::record_key(&k));
        }
    }
    Some(out)
}

/// The factions an actor base record lists with a rank of 0 or more
/// (`SNAM`: a faction FormID, then a signed rank byte), as record keys;
/// `None` when the record cannot be read, names a template (`TPLT`) or a
/// `SNAM` is not 5 bytes.
fn base_factions(store: &Store, max: u64, base: &fo4_plugin::FormKey) -> Option<Vec<String>> {
    let (r, plugin) = store.raw_with_plugin(base, &Budget::new(max)).ok()??;
    if r.signature != *b"NPC_" || r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
        return None;
    }
    let mut out = Vec::new();
    for s in r.subrecords.iter().filter(|s| s.signature == *b"SNAM") {
        let d = r.data(s);
        if d.len() != 5 {
            return None;
        }
        if (d[4] as i8) < 0 {
            continue;
        }
        let id = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        if let Some(k) = store
            .order()
            .remap(plugin, id, &r.source.file, s.offset)
            .ok()
            .flatten()
        {
            out.push(crate::bind::record_key(&k));
        }
    }
    Some(out)
}

/// Delivers `OnLockStateChanged()` for each reference whose held lock a
/// script's `Lock` changed since the last call
/// (`rules::LOCK_STATE_EVENT_SCRIPT`), in the order changed.
pub fn deliver_lock_changes(
    vm: &mut Vm<'_>,
    store: &Store,
    b: &Budget,
) -> Result<Vec<Raised>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for o in std::mem::take(&mut vm.world.runstate.lock_changed) {
        let t = vm.world.now[crate::world::Clock::Real as usize];
        let what = format!("a script's lock change on {}", vm.world.objects[o].label);
        vm.rules.insert(rules::LOCK_STATE_EVENT_SCRIPT);
        vm.world.runstate.log.push((t, what.clone()));
        vm.world
            .runstate
            .count("locks\ta script's lock change raised its event");
        let runs = player::deliver_event(vm, store, o, ON_LOCK_STATE_CHANGED, Vec::new(), b)?.0;
        out.push(Raised { t, what, runs });
    }
    Ok(out)
}

/// The caller's unlock of a placed reference (`quest_run --assume-unlock`,
/// the player picking its lock): the run holds it unlocked from now on
/// (answered under `rules::LOCK_STATE`), and under
/// `rules::LOCK_STATE_EVENT` `OnLockStateChanged()` runs on the
/// reference's own scripts and the aliases holding it.
pub fn unlock(
    vm: &mut Vm<'_>,
    store: &Store,
    reference: ObjId,
    b: &Budget,
) -> Result<Raised, Box<dyn std::error::Error>> {
    let t = vm.world.now[crate::world::Clock::Real as usize];
    let what = format!("{} is unlocked", vm.world.objects[reference].label);
    if let Some(k) = vm.world.objects[reference].key.clone() {
        vm.world.runstate.open_locks.remove(&k);
        vm.world.runstate.locked.insert(k, false);
    }
    vm.world.runstate.log.push((t, what.clone()));
    vm.world.runstate.count("locks	unlocked by the caller");
    let runs = if vm.world.runstate.lock_events {
        vm.rules.insert(rules::LOCK_STATE_EVENT);
        player::deliver_event(vm, store, reference, ON_LOCK_STATE_CHANGED, Vec::new(), b)?.0
    } else {
        Vec::new()
    };
    Ok(Raised { t, what, runs })
}

/// The event a lock change raises.
pub const ON_LOCK_STATE_CHANGED: &str = "onlockstatechanged";
