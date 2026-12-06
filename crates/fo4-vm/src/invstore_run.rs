//! The inventory model in a run (`crate::invstore`, `quest_run
//! --inventories`): the item natives answered and followed, the caller's
//! item lines applied, and the events the model's changes raise.
//!
//! - `GetItemCount`, `IsEquipped`, `GetContainer` answer from the model
//!   (`inventory_item_natives_v1`, `inventory_equip_natives_v1`); the
//!   caller's `--assume-item-count` is read first, an explicit override.
//! - `AddItem`, `RemoveItem`, `RemoveAllItems`, `EquipItem`, `UnequipItem`
//!   change the model and are then left to the other hosts, recorded as
//!   before. A change the model cannot follow (an undetermined item or
//!   count) opens what it may have changed; one on an undetermined holder
//!   opens that item for every holder (`Inventories::lost_items`).
//! - Their events (`inventory_model_events_v1`) wait in
//!   `RunState::item_changes` until the calling job ends ([`deliver`]).
use crate::{
    avstore::Holder,
    fight::Raised,
    host::{NativeCall, Reply},
    invstore::Used,
    rules,
    runstate::{arg_key, receiver_key},
    world::{ObjId, Val, World},
    Vm,
};
use fo4_core::Budget;
use fo4_plugin::typed::Store;

/// The natives [`native`] answers or follows.
pub const NATIVES: [&str; 8] = [
    "objectreference.getitemcount",
    "objectreference.additem",
    "objectreference.removeitem",
    "objectreference.removeallitems",
    "objectreference.getcontainer",
    "actor.isequipped",
    "actor.equipitem",
    "actor.unequipitem",
];

/// A change of the model waiting for its event.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// `count` of `item` added to `holder` (keys), from `source`.
    Added {
        holder: String,
        item: String,
        count: i64,
        source: Option<String>,
    },
    /// `count` of `item` removed from `holder`, to `dest`.
    Removed {
        holder: String,
        item: String,
        count: i64,
        dest: Option<String>,
    },
    /// A placed reference moved from `old` into `new`.
    Moved {
        reference: String,
        new: Option<String>,
        old: Option<String>,
    },
}

fn int(v: Option<&Val>) -> Option<i64> {
    match v {
        Some(Val::Int(n)) => Some(i64::from(*n)),
        _ => None,
    }
}

/// A holder argument: `Ok(None)` for none, `Err` when undetermined.
fn holder_arg(v: Option<&Val>, w: &World) -> Result<Option<String>, ()> {
    match v {
        None | Some(Val::None) => Ok(None),
        Some(Val::Object(o)) if w.player == Some(*o) => Ok(Some("player".into())),
        Some(Val::Object(o)) => w
            .objects
            .get(*o)
            .and_then(|x| x.key.clone())
            .map(Some)
            .ok_or(()),
        _ => Err(()),
    }
}

fn is_placed(store: &Store, k: &str) -> bool {
    crate::data::key_record(k)
        .and_then(|f| store.signature(&f))
        .is_some_and(|s| s == *b"REFR" || s == *b"ACHR")
}

/// Answers or follows the item natives under the model; `None` leaves the
/// call to the other hosts, as before.
pub fn native(store: &Store, max: u64, c: &NativeCall, w: &mut World) -> Option<Reply> {
    let full = c.full_name();
    let name = full.rsplit('.').next().unwrap_or_default().to_string();
    let mut used = Used::new();
    let reply = native_in(store, max, c, w, &name, &mut used);
    for u in used {
        w.runstate.using(u);
    }
    reply
}

fn native_in(
    store: &Store,
    max: u64,
    c: &NativeCall,
    w: &mut World,
    name: &str,
    used: &mut Used,
) -> Option<Reply> {
    let holder = receiver_key(c, w);
    let item = arg_key(c.args.first(), w);
    let dest = holder_arg(c.args.get(3), w);
    let to = holder_arg(c.args.first(), w);
    let now = w.now[crate::world::Clock::Real as usize];
    // The assumption answers GetItemCount before the model.
    if name == "getitemcount" {
        if let (Some(h), Some(i)) = (&holder, &item) {
            if let Some(n) = w.runstate.item_counts.get(&(h.clone(), i.clone())) {
                let n = *n;
                w.runstate
                    .count("item counts\tanswered from the caller's assumption");
                return Some(Reply::Value(Val::Int(n)));
            }
        }
    }
    if w.preset.holds(rules::INVENTORY_NATIVES) {
        // The measured preset holds the item natives
        // (`inventory_item_natives_v1`): none is answered or followed; the
        // model's inventories are open (`crate::preset`).
        w.runstate.count(format!(
            "items\t{name} not answered: the measured preset holds inventory_item_natives_v1"
        ));
        return None;
    }
    if name == "getcontainer" {
        let Some(hk) = holder.filter(|h| is_placed(store, h)) else {
            w.runstate
                .count("items\tGetContainer not answered: the receiver is not a placed reference");
            return None;
        };
        used.insert(rules::INVENTORY_NATIVES);
        w.runstate
            .count("items\tGetContainer answered from the model");
        let Some(h) = w.runstate.items.moved.get(&hk).cloned() else {
            return Some(Reply::Value(Val::None));
        };
        if h == "player" {
            return Some(Reply::Value(Val::Object(w.player("objectreference"))));
        }
        let f = crate::data::key_record(&h)?;
        let o =
            crate::data::record_object(w, store, &f, "objectreference", &Budget::new(max)).ok()?;
        return Some(Reply::Value(Val::Object(o)));
    }
    let s = &mut w.runstate;
    sync(s, now);
    let mut avs = if s.avs.on { Some(&mut s.avs) } else { None };
    let inv = &mut s.items;
    let Some(who) = holder.as_deref().and_then(Holder::of_key) else {
        // An undetermined holder: a change may have reached any holder.
        match (name, &item) {
            ("additem" | "removeitem" | "equipitem" | "unequipitem", Some(i)) => {
                inv.lost_items.insert(i.clone());
                s.count(format!(
                    "items\t{name} on an undetermined holder: the item is open for every holder"
                ));
            }
            ("additem" | "removeitem" | "removeallitems", _) => {
                inv.lost_all = true;
                s.count(format!(
                    "items\t{name} on an undetermined holder: every count is open"
                ));
            }
            _ => s.count(format!(
                "items\t{name} not answered: the receiver is not a known reference"
            )),
        }
        return None;
    };
    let hk = who.key();
    if name == "removeallitems" {
        used.insert(rules::INVENTORY_NATIVES);
        match to {
            Ok(t) => {
                let th = t.as_deref().and_then(Holder::of_key);
                inv.remove_all(store, max, &who, th.as_ref(), avs, used);
                s.log.push((now, format!("everything {hk} held removed")));
                s.count("items\tRemoveAllItems followed");
            }
            Err(()) => {
                inv.remove_all(store, max, &who, None, avs, used);
                inv.lost_all = true;
                s.count("items\tRemoveAllItems to an undetermined holder: every count is open");
            }
        }
        return None;
    }
    let Some(i) = item else {
        match name {
            "additem" | "removeitem" if !c.args.is_empty() => {
                inv.open_all(
                    store,
                    max,
                    &who,
                    "a change of an undetermined item",
                    avs,
                    used,
                );
                s.count(format!(
                    "items\t{name} of an undetermined item: the holder's counts are open"
                ));
            }
            _ => s.count(format!(
                "items\t{name} not answered: the item argument is not a known record"
            )),
        }
        return None;
    };
    let Some(f) = crate::data::key_record(&i) else {
        s.count(format!(
            "items\t{name} not answered: the item argument is not a record"
        ));
        return None;
    };
    match name {
        "getitemcount" => match inv.count(store, max, &who, &i, avs, used) {
            Ok(n) => {
                used.insert(rules::INVENTORY_NATIVES);
                s.count("items\tGetItemCount answered from the model");
                let n = n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
                Some(Reply::Value(Val::Int(n)))
            }
            Err(why) => {
                s.count(format!("items\tGetItemCount not answered: {why}"));
                None
            }
        },
        "isequipped" => match inv.is_worn(store, max, &who, &i, avs, used) {
            Ok(v) => {
                used.insert(rules::INVENTORY_EQUIP);
                s.count("items\tIsEquipped answered from the model");
                Some(Reply::Value(Val::Bool(v)))
            }
            Err(why) => {
                s.count(format!("items\tIsEquipped not answered: {why}"));
                None
            }
        },
        "equipitem" => {
            used.insert(rules::INVENTORY_EQUIP);
            inv.equip(store, max, &who, &f, avs, used);
            s.log.push((now, format!("{i} put on by {hk}")));
            s.count("items\tEquipItem followed");
            None
        }
        "unequipitem" => {
            used.insert(rules::INVENTORY_EQUIP);
            inv.unequip(store, max, &who, &i, avs, used);
            s.log.push((now, format!("{i} taken off by {hk}")));
            s.count("items\tUnequipItem followed");
            None
        }
        "additem" if is_placed(store, &i) => {
            // A placed reference moves into the holder: one of its base.
            used.insert(rules::INVENTORY_NATIVES);
            let old = inv.moved.insert(i.clone(), hk.clone());
            if let Some(o) = old.as_deref().and_then(Holder::of_key) {
                if let Some(base) = crate::bind::base_of(store, &f, &Budget::new(max))
                    .ok()
                    .flatten()
                {
                    let _ = inv.remove(
                        store,
                        max,
                        &o,
                        &crate::bind::record_key(&base),
                        1,
                        avs.as_deref_mut(),
                        used,
                    );
                }
            }
            match crate::bind::base_of(store, &f, &Budget::new(max))
                .ok()
                .flatten()
            {
                Some(base) => inv.add(store, max, &who, &base, 1, avs, used),
                None => inv.open_all(
                    store,
                    max,
                    &who,
                    "a reference whose base could not be read moved in",
                    avs,
                    used,
                ),
            }
            s.item_changes.push(Change::Moved {
                reference: i.clone(),
                new: Some(hk.clone()),
                old,
            });
            s.log.push((now, format!("{i} moved into {hk} by AddItem")));
            s.count("items\tAddItem of a placed reference followed");
            None
        }
        "additem" => {
            used.insert(rules::INVENTORY_NATIVES);
            let Some(n) = int(c.args.get(1)) else {
                inv.open_item(
                    store,
                    max,
                    &who,
                    &i,
                    "an AddItem of an undetermined count",
                    avs,
                    used,
                );
                s.count("items\tAddItem of an undetermined count: the item's count is open");
                return None;
            };
            inv.add(store, max, &who, &f, n, avs, used);
            s.item_changes.push(Change::Added {
                holder: hk.clone(),
                item: i.clone(),
                count: n,
                source: None,
            });
            s.log.push((now, format!("{n} of {i} added to {hk}")));
            s.count("items\tAddItem followed");
            None
        }
        "removeitem" => {
            used.insert(rules::INVENTORY_NATIVES);
            let dest = match dest {
                Ok(d) => d,
                Err(()) => {
                    inv.lost_items.insert(i.clone());
                    let _ = inv.remove(store, max, &who, &i, i64::MAX, avs, used);
                    inv.open_item(
                        store,
                        max,
                        &who,
                        &i,
                        "a RemoveItem to an undetermined holder",
                        None,
                        used,
                    );
                    s.count("items\tRemoveItem to an undetermined holder: the item is open for every holder");
                    return None;
                }
            };
            let Some(n) = int(c.args.get(1)) else {
                inv.open_item(
                    store,
                    max,
                    &who,
                    &i,
                    "a RemoveItem of an undetermined count",
                    avs,
                    used,
                );
                if let Some(d) = dest.as_deref().and_then(Holder::of_key) {
                    inv.open_item(
                        store,
                        max,
                        &d,
                        &i,
                        "a RemoveItem of an undetermined count put some here",
                        None,
                        used,
                    );
                }
                s.count("items\tRemoveItem of an undetermined count: the item's count is open");
                return None;
            };
            let taken = inv.remove(store, max, &who, &i, n, avs.as_deref_mut(), used);
            match (&taken, dest.as_deref().and_then(Holder::of_key)) {
                (Ok(t), Some(d)) => inv.add(store, max, &d, &f, *t, avs, used),
                (Err(_), Some(d)) => inv.open_item(
                    store,
                    max,
                    &d,
                    &i,
                    "a RemoveItem of an open count put some here",
                    avs,
                    used,
                ),
                _ => {}
            }
            let count = taken.as_ref().copied().unwrap_or(n);
            s.item_changes.push(Change::Removed {
                holder: hk.clone(),
                item: i.clone(),
                count,
                dest: dest.clone(),
            });
            if let Some(d) = &dest {
                s.item_changes.push(Change::Added {
                    holder: d.clone(),
                    item: i.clone(),
                    count,
                    source: Some(hk.clone()),
                });
            }
            s.log.push((
                now,
                match taken {
                    Ok(t) => format!("{t} of {i} removed from {hk}"),
                    Err(_) => format!("{i} removed from {hk} (its count was open)"),
                },
            ));
            s.count("items\tRemoveItem followed");
            None
        }
        _ => None,
    }
}

/// Gives the model the run's present second and, for LVLG's live value
/// (`--item-list-global` with `--global-values`), the globals the run set.
fn sync(s: &mut crate::runstate::RunState, now: f64) {
    s.items.now = now;
    if s.items.readings.list_global && s.globals {
        s.items.live_globals = s.values.clone();
        s.items.open_globals = s.open_values.clone();
    }
}

/// Reads the player's over-encumbered state again
/// (`--item-over-encumbered`, `inventory_over_encumbered_it1_v1`) into
/// `Inventories::burden` for a driver to read; the rules it relied on.
pub fn refresh_burden(s: &mut crate::runstate::RunState, store: &Store, max: u64) -> Used {
    let mut used = Used::new();
    if !s.items.on || !s.items.readings.over_encumbered {
        return used;
    }
    let now = s.items.now;
    sync(s, now);
    let got = s.items.player_over(store, max, &mut s.avs, &mut used);
    s.items.burden = Some(got);
    used
}

fn object_of(vm: &mut Vm<'_>, store: &Store, k: &str, b: &Budget) -> Option<ObjId> {
    if k == "player" {
        return Some(vm.world.player("actor"));
    }
    let f = crate::data::key_record(k)?;
    crate::data::record_object(&mut vm.world, store, &f, "objectreference", b).ok()
}

/// Delivers the events the model's changes wait for, in order
/// (`rules::INVENTORY_EVENTS`): `OnItemAdded(item, count, none, source)`
/// and `OnItemRemoved(item, count, none, destination)` through the kept
/// filters (with `--item-added-events`), `OnContainerChanged(new, old)`
/// on a moved reference (with `--container-change-events`).
pub fn deliver(
    vm: &mut Vm<'_>,
    store: &Store,
    b: &Budget,
) -> Result<Vec<Raised>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for ch in std::mem::take(&mut vm.world.runstate.item_changes) {
        let t = vm.world.now[crate::world::Clock::Real as usize];
        match ch {
            Change::Added {
                holder,
                item,
                count,
                source: other,
            }
            | Change::Removed {
                holder,
                item,
                count,
                dest: other,
            } if !vm.world.runstate.inventory.events => {
                let _ = (holder, item, count, other);
            }
            Change::Added {
                holder,
                item,
                count,
                source,
            } => {
                let what = format!("{count} of {item} added to {holder} (the model's AddItem)");
                let runs =
                    item_event(vm, store, &holder, &item, count, source.as_deref(), true, b)?;
                out.push(Raised { t, what, runs });
            }
            Change::Removed {
                holder,
                item,
                count,
                dest,
            } => {
                let what =
                    format!("{count} of {item} removed from {holder} (the model's RemoveItem)");
                let runs = item_event(vm, store, &holder, &item, count, dest.as_deref(), false, b)?;
                out.push(Raised { t, what, runs });
            }
            Change::Moved {
                reference,
                new,
                old,
            } => {
                if !vm.world.runstate.chain.container {
                    continue;
                }
                let Some(r) = object_of(vm, store, &reference, b) else {
                    continue;
                };
                let n = new.as_deref().and_then(|x| object_of(vm, store, x, b));
                let o = old.as_deref().and_then(|x| object_of(vm, store, x, b));
                vm.rules.insert(rules::INVENTORY_EVENTS);
                vm.world
                    .runstate
                    .count("items\ta moved reference raised OnContainerChanged");
                let mut raised = crate::chain::container_changed(vm, store, r, n, o, b)?;
                raised.what = format!("{} (the model's AddItem)", raised.what);
                out.push(raised);
            }
        }
    }
    Ok(out)
}

/// `OnItemAdded` (or `OnItemRemoved`) of one change through the kept
/// filters.
#[allow(clippy::too_many_arguments)]
fn item_event(
    vm: &mut Vm<'_>,
    store: &Store,
    holder: &str,
    item: &str,
    count: i64,
    other: Option<&str>,
    added: bool,
    b: &Budget,
) -> Result<Vec<crate::player::Delivery>, Box<dyn std::error::Error>> {
    let (Some(h), Some(i)) = (
        object_of(vm, store, holder, b),
        object_of(vm, store, item, b),
    ) else {
        return Ok(Vec::new());
    };
    let o = other.and_then(|x| object_of(vm, store, x, b));
    vm.rules.insert(rules::INVENTORY_EVENTS);
    vm.rules.insert(rules::ITEM_ADDED_EVENT);
    let n = count.clamp(0, i64::from(i32::MAX)) as i32;
    let args = vec![
        Val::Object(i),
        Val::Int(n),
        Val::None,
        o.map(Val::Object).unwrap_or(Val::None),
    ];
    let (event, prefix) = if added {
        (crate::inventory::ON_ITEM_ADDED, "items added by the model")
    } else {
        (
            crate::inventory::ON_ITEM_REMOVED,
            "items removed by the model",
        )
    };
    crate::inventory::deliver_filtered(vm, store, h, i, event, args, prefix, b)
}

/// The caller's item added (`--assume-item-added`) also reaches the
/// model, when it is on.
pub fn caller_added(store: &Store, w: &mut World, holder: ObjId, item: ObjId, count: i32) {
    let hk = if Some(holder) == w.player {
        Some("player".to_string())
    } else {
        w.objects[holder].key.clone()
    };
    let ik = w.objects[item].key.clone();
    let now = w.now[crate::world::Clock::Real as usize];
    let s = &mut w.runstate;
    let max = s.items.max;
    let (Some(who), Some(f)) = (
        hk.as_deref().and_then(Holder::of_key),
        ik.as_deref().and_then(crate::data::key_record),
    ) else {
        s.count(
            "items\tthe caller's item added not followed: the holder or the item is not a record",
        );
        return;
    };
    let mut used = Used::new();
    sync(s, now);
    let avs = if s.avs.on { Some(&mut s.avs) } else { None };
    s.items
        .add(store, max, &who, &f, i64::from(count), avs, &mut used);
    used.insert(rules::INVENTORY_SET_BY_CALLER);
    for u in used {
        s.using(u);
    }
    s.count("items\tthe caller's item added followed by the model");
}
