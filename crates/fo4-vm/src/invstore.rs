//! The inventory model (`spec/items.md`): what the player, a placed actor
//! and a placed container hold and wear, started from the records and
//! changed by the run, answering condition function 47 and the item
//! natives in place of the caller's assumptions.
//!
//! Off by default (`quest_run --inventories`). What is a fact and what is
//! not:
//!
//! - **Facts from the data** (format readings, `fo4_plugin::items`): the
//!   CNTO entries of a container and an actor base with their counts, a
//!   leveled item list's entries with their level and count and its LVLD,
//!   LVLF bytes, the value and weight of the item types whose layout is
//!   read, an armour's BOD2 slot word, an actor base's default outfit.
//! - **Pending** (`spec/hypotheses.tsv`): a holder starts with its base's
//!   entries and nothing else (`inventory_start_records_v1`); an actor
//!   also holds and wears one of each item of its base's default outfit
//!   (`inventory_outfit_worn_v1`); a leveled list gives what its level,
//!   flags, chance of nothing and counts decide, the holder's level being
//!   the actor's (from the actor-value store) or, for a container, the
//!   player's (`inventory_leveled_list_v1`); the natives' changes
//!   (`inventory_item_natives_v1`, `inventory_equip_natives_v1`); the sum
//!   of the weights carried (`inventory_carried_weight_v1`).
//! - **A declared random source, never the game's draw**
//!   (`inventory_leveled_draw_seeded_v1`, `--item-leveled-seed SEED`):
//!   where a leveled list leaves a choice (an entry among several, a chance
//!   of nothing), FNV-1a 64 of the seed, the holder, the list and the
//!   draw's number picks. Without a seed the items such a list could give
//!   are open (`GetItemCount` of them is not answered).
//! - **Left out** (answered with the reason): a templated actor base (which
//!   template slot gives the inventory is not established), a leveled
//!   actor base, a placed reference whose base holds no inventory, a list
//!   field whose meaning is not read (LVLM not zero, LVLG, LLKC, LVSG,
//!   ONAM, an entry's byte 10), the weight of a weapon (WEAP's layout is not
//!   read), what a container holds after a reset, what an actor wears
//!   beyond its outfit, and every effect of the weight carried
//!   (encumbrance is not measured).
use crate::{
    avstore::{ActorValues, Holder},
    bind, rules,
};
use fo4_core::Budget;
use fo4_plugin::{
    items::{self, LeveledItem, ValueWeight},
    typed::Store,
    FormKey,
};
use std::collections::{BTreeMap, BTreeSet};

/// The rules relied on, gathered by the caller.
pub type Used = BTreeSet<&'static str>;

/// The deepest chain of leveled lists followed.
pub const MAX_DEPTH: usize = 16;
/// The most draws one list gives at once (LVLF bit 1 draws each of a
/// count on its own).
pub const MAX_DRAWS: i64 = 4096;

/// The words every output that used the declared source carries.
pub const SOURCE_WORDS: &str =
    "drawn by the declared random source (FNV-1a 64 of --item-leveled-seed, the holder, the list and the draw's number), not the game's draw";

/// What one holder holds and wears.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inv {
    /// Items whose count is known, by record key.
    pub counts: BTreeMap<String, i64>,
    /// Items whose count is open, with the reason.
    pub open: BTreeMap<String, &'static str>,
    /// The whole inventory is open, with the reason.
    pub all_open: Option<&'static str>,
    /// Items worn.
    pub worn: BTreeSet<String>,
    /// Items whose worn state is open, with the reason.
    pub worn_open: BTreeMap<String, &'static str>,
}

/// The model (kept in `crate::runstate::RunState`).
#[derive(Debug, Default, Clone)]
pub struct Inventories {
    /// `quest_run --inventories`.
    pub on: bool,
    /// `--item-leveled-seed SEED`: the declared random source.
    pub seed: Option<u64>,
    /// The player's base (`--player-base`).
    pub player_base: Option<FormKey>,
    held: BTreeMap<String, Inv>,
    /// Placed references the run moved into a holder: the reference's key
    /// to the holder's key (`player` or a record key).
    pub moved: BTreeMap<String, String>,
    lists: BTreeMap<FormKey, Result<LeveledItem, &'static str>>,
    stats: BTreeMap<FormKey, Result<Option<ValueWeight>, &'static str>>,
    draw_no: BTreeMap<(String, String), u64>,
    /// What the declared source drew, in order (each line names it).
    pub draws: Vec<String>,
    /// Items a change on an undetermined holder may have reached: open
    /// for every holder.
    pub lost_items: BTreeSet<String>,
    /// A change of an undetermined item on an undetermined holder: every
    /// count is open.
    pub lost_all: bool,
    /// The memory bound of a record read (the manifest's).
    pub max: u64,
}

/// The reason a change on an undetermined holder gives.
pub const LOST: &str =
    "a change on an undetermined holder (or of an undetermined item) may have reached it";

/// The holder's key ([`Holder::key`]).
fn hkey(who: &Holder) -> String {
    who.key()
}

fn fnv(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for x in bytes {
            h ^= u64::from(*x);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    eat(&seed.to_le_bytes());
    for p in parts {
        eat(p);
        eat(&[0]);
    }
    h
}

/// The declared source's number for one draw: FNV-1a 64 of the seed, the
/// holder's key, the list's key and the draw's number, then `what` (an
/// entry pick or a chance roll).
pub fn draw(seed: u64, holder: &str, list: &str, n: u64, what: &str) -> u64 {
    fnv(
        seed,
        &[
            holder.as_bytes(),
            list.as_bytes(),
            &n.to_le_bytes(),
            what.as_bytes(),
        ],
    )
}

/// The record types the model counts as items a holder can hold.
const ITEM_TYPES: [&[u8; 4]; 12] = [
    b"ALCH", b"AMMO", b"ARMO", b"BOOK", b"KEYM", b"MISC", b"NOTE", b"WEAP", b"CMPO", b"LIGH",
    b"INGR", b"OMOD",
];

/// The reason an inventory whose base is templated gives.
pub const TEMPLATED: &str =
    "a templated actor base: which template gives the inventory is not established";

impl Inventories {
    /// The inventory of a holder, started from the records the first time
    /// it is asked for.
    fn start(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> &mut Inv {
        let k = hkey(who);
        if !self.held.contains_key(&k) {
            let inv = self.read_start(store, max, who, avs, used);
            self.held.insert(k.clone(), inv);
        }
        self.held.get_mut(&k).expect("inserted above")
    }

    fn read_start(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Inv {
        let mut inv = Inv::default();
        let b = Budget::new(max);
        let all_open = |why: &'static str| Inv {
            all_open: Some(why),
            ..Inv::default()
        };
        // The base and the level its leveled lists are read at.
        let (base, actor) = match who {
            Holder::Player => match self.player_base.clone() {
                Some(p) => (p, true),
                None => return all_open("the player's base is not named (--player-base)"),
            },
            Holder::Ref(r) => {
                let placed = match store.signature(r) {
                    Some(s) if s == *b"REFR" || s == *b"ACHR" => s,
                    Some(_) => return all_open("the holder is not a placed reference"),
                    None => return all_open("the holder names no record"),
                };
                match bind::base_of(store, r, &b) {
                    Ok(Some(base)) => (base, placed == *b"ACHR"),
                    _ => return all_open("the reference's base could not be read"),
                }
            }
        };
        let level = match (actor, avs) {
            (_, None) => None,
            (true, Some(a)) => a.level(store, max, who, used).ok(),
            (false, Some(a)) => a.player_level,
        };
        let Some((r, plugin)) = store.raw_with_plugin(&base, &b).ok().flatten() else {
            return all_open("the holder's base could not be read");
        };
        match &r.signature {
            b"CONT" if !actor => {}
            b"NPC_" if actor => {
                if r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
                    return all_open(TEMPLATED);
                }
            }
            b"LVLN" => return all_open("a leveled actor base: which actor it gives is not drawn"),
            _ => {
                return all_open(
                    "the reference's base is neither a container nor an actor: the records give it no inventory",
                )
            }
        }
        let Ok(entries) = items::item_entries(&r, store.order(), plugin, &b) else {
            return all_open("the base's CNTO could not be read");
        };
        used.insert(rules::INVENTORY_START);
        let key = hkey(who);
        for e in entries {
            match e.item {
                Some(item) => self.give(
                    store,
                    max,
                    &mut inv,
                    &key,
                    &item,
                    i64::from(e.count),
                    level,
                    0,
                    used,
                ),
                None => {
                    inv.all_open = Some("a CNTO entry names no record");
                }
            }
        }
        if actor {
            let outfit = items::default_outfit(&r, store.order(), plugin)
                .ok()
                .flatten()
                .and_then(|o| store.raw_with_plugin(&o, &b).ok().flatten())
                .and_then(|(or, op)| items::outfit_items(&or, store.order(), op).ok());
            if let Some(list) = outfit {
                used.insert(rules::INVENTORY_OUTFIT);
                for item in list {
                    let before = inv.clone();
                    self.give(store, max, &mut inv, &key, &item, 1, level, 0, used);
                    for (k, n) in &inv.counts {
                        if before.counts.get(k).copied().unwrap_or(0) < *n {
                            inv.worn.insert(k.clone());
                        }
                    }
                    for (k, why) in &inv.open {
                        if !before.open.contains_key(k) {
                            inv.worn_open.insert(k.clone(), why);
                        }
                    }
                }
            }
        }
        inv
    }

    /// Gives `n` of `item` (an item record, or a leveled list read as the
    /// list's rule says) to `inv`.
    #[allow(clippy::too_many_arguments)]
    fn give(
        &mut self,
        store: &Store,
        max: u64,
        inv: &mut Inv,
        holder: &str,
        item: &FormKey,
        n: i64,
        level: Option<i32>,
        depth: usize,
        used: &mut Used,
    ) {
        let k = bind::record_key(item);
        match store.signature(item) {
            Some(s) if s == *b"LVLI" => {
                self.give_list(store, max, inv, holder, item, n, level, depth, used)
            }
            Some(s) if ITEM_TYPES.contains(&&s) => {
                *inv.counts.entry(k).or_default() += n;
            }
            Some(_) => {
                inv.open.insert(
                    k,
                    "an entry names a record that is not an item the model counts",
                );
            }
            None => {
                inv.open.insert(k, "an entry names no winning record");
            }
        }
    }

    fn list(&mut self, store: &Store, max: u64, k: &FormKey) -> Result<LeveledItem, &'static str> {
        if let Some(l) = self.lists.get(k) {
            return l.clone();
        }
        let got = store
            .raw_with_plugin(k, &Budget::new(max))
            .ok()
            .flatten()
            .ok_or("the leveled list could not be read")
            .and_then(|(r, p)| {
                LeveledItem::decode(&r, store.order(), p, &Budget::new(max))
                    .map_err(|_| "the leveled list could not be read")
            });
        self.lists.insert(k.clone(), got.clone());
        got
    }

    /// Every item a leveled list could give, through its nested lists.
    fn possible(
        &mut self,
        store: &Store,
        max: u64,
        list: &FormKey,
        depth: usize,
        out: &mut BTreeSet<String>,
    ) -> Result<(), &'static str> {
        if depth > MAX_DEPTH {
            return Err("leveled lists nested deeper than the model follows");
        }
        let l = self.list(store, max, list)?;
        for e in &l.entries {
            let Some(i) = &e.item else { continue };
            if store.signature(i) == Some(*b"LVLI") {
                self.possible(store, max, i, depth + 1, out)?;
            } else {
                out.insert(bind::record_key(i));
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn give_list(
        &mut self,
        store: &Store,
        max: u64,
        inv: &mut Inv,
        holder: &str,
        list: &FormKey,
        times: i64,
        level: Option<i32>,
        depth: usize,
        used: &mut Used,
    ) {
        let mut possible = BTreeSet::new();
        if let Err(why) = self.possible(store, max, list, depth, &mut possible) {
            inv.all_open = Some(why);
            return;
        }
        let undecided = |inv: &mut Inv, why: &'static str| {
            for p in &possible {
                inv.open.insert(p.clone(), why);
            }
        };
        if times <= 0 {
            return;
        }
        let Ok(l) = self.list(store, max, list) else {
            inv.all_open = Some("the leveled list could not be read");
            return;
        };
        if l.lvlm.unwrap_or(0) != 0 || l.global.is_some() || !l.unread_fields.is_empty() {
            return undecided(
                inv,
                "the list carries a field whose meaning is not read (LVLM not zero, LVLG, LLKC, LVSG or ONAM)",
            );
        }
        let flags = l.flags.unwrap_or(0);
        if flags & !(items::LVLF_ALL_LEVELS | items::LVLF_EACH | items::LVLF_USE_ALL) != 0 {
            return undecided(inv, "the list's LVLF has a bit whose meaning is not read");
        }
        let Some(level) = level else {
            return undecided(
                inv,
                "the holder's level is not known (the actor-value store is off or does not answer)",
            );
        };
        used.insert(rules::INVENTORY_LEVELED);
        let mut eligible: Vec<&items::LeveledItemEntry> = l
            .entries
            .iter()
            .filter(|e| i32::from(e.level) <= level)
            .collect();
        if flags & items::LVLF_ALL_LEVELS == 0 {
            if let Some(top) = eligible.iter().map(|e| e.level).max() {
                eligible.retain(|e| e.level == top);
            }
        }
        if eligible.iter().any(|e| e.unread[2] != 0) {
            return undecided(inv, "an entry's byte 10 is not zero and is not read");
        }
        let each = flags & items::LVLF_EACH != 0;
        let (rounds, mult) = if each { (times, 1) } else { (1, times) };
        if rounds > MAX_DRAWS {
            return undecided(inv, "more draws than the model makes at once");
        }
        let none = l.chance_none.unwrap_or(0);
        let use_all = flags & items::LVLF_USE_ALL != 0;
        let lk = bind::record_key(list);
        let eligible: Vec<(Option<FormKey>, i64)> = eligible
            .iter()
            .map(|e| (e.item.clone(), i64::from(e.count)))
            .collect();
        for _ in 0..rounds {
            if none >= 100 {
                continue;
            }
            let needs_pick = !use_all && eligible.len() > 1;
            let n = if none > 0 || needs_pick {
                let Some(seed) = self.seed else {
                    return undecided(
                        inv,
                        "the list leaves a choice and no random source is declared (--item-leveled-seed)",
                    );
                };
                let c = self
                    .draw_no
                    .entry((holder.to_string(), lk.clone()))
                    .or_default();
                *c += 1;
                Some((seed, *c))
            } else {
                None
            };
            if let (Some((seed, no)), true) = (n, none > 0) {
                used.insert(rules::INVENTORY_DRAW_SEEDED);
                let roll = draw(seed, holder, &lk, no, "none") % 100;
                let nothing = roll < u64::from(none);
                self.draws.push(format!(
                    "{holder} {lk} draw {no}: chance of nothing {none}, roll {roll}: {} ({SOURCE_WORDS})",
                    if nothing { "nothing" } else { "something" }
                ));
                if nothing {
                    continue;
                }
            }
            let picked: Vec<(Option<FormKey>, i64)> = if use_all || eligible.len() <= 1 {
                eligible.clone()
            } else {
                let (seed, no) = n.expect("a pick has a number");
                used.insert(rules::INVENTORY_DRAW_SEEDED);
                let i = (draw(seed, holder, &lk, no, "pick") % eligible.len() as u64) as usize;
                self.draws.push(format!(
                    "{holder} {lk} draw {no}: entry {} of {} ({SOURCE_WORDS})",
                    i + 1,
                    eligible.len()
                ));
                vec![eligible[i].clone()]
            };
            for (item, count) in picked {
                match item {
                    Some(i) => self.give(
                        store,
                        max,
                        inv,
                        holder,
                        &i,
                        count.saturating_mul(mult),
                        Some(level),
                        depth + 1,
                        used,
                    ),
                    None => inv.all_open = Some("a leveled entry names no record"),
                }
            }
        }
    }

    /// The count of `item` (a record key) `who` holds.
    pub fn count(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Result<i64, &'static str> {
        let ik = crate::data::key_record(item).ok_or("the item is not a record key")?;
        match store.signature(&ik) {
            Some(s) if s == *b"LVLI" => return Err("the argument is a leveled list"),
            Some(s) if s == *b"FLST" || s == *b"KYWD" => {
                return Err(
                    "a form list or keyword argument: counts by list or keyword are not read",
                )
            }
            _ => {}
        }
        if self.lost_all || self.lost_items.contains(item) {
            return Err(LOST);
        }
        let inv = self.start(store, max, who, avs, used);
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if let Some(why) = inv.open.get(item) {
            return Err(why);
        }
        Ok(inv.counts.get(item).copied().unwrap_or(0))
    }

    /// A change the model cannot follow left every count of `who` open.
    pub fn open_all(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        why: &'static str,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let inv = self.start(store, max, who, avs, used);
        inv.all_open = Some(why);
    }

    /// `AddItem`: `n` of `item` (an item record or a leveled list).
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &FormKey,
        n: i64,
        mut avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let level = match (who, avs.as_deref_mut()) {
            (Holder::Player, Some(a)) => a.player_level,
            (Holder::Ref(r), Some(a)) if store.signature(r) == Some(*b"ACHR") => {
                a.level(store, max, who, used).ok()
            }
            (_, Some(a)) => a.player_level,
            (_, None) => None,
        };
        let key = hkey(who);
        let mut inv = std::mem::take(self.start(store, max, who, avs, used));
        self.give(store, max, &mut inv, &key, item, n, level, 0, used);
        self.held.insert(key, inv);
    }

    /// An item whose count a change the model cannot follow left open.
    #[allow(clippy::too_many_arguments)]
    pub fn open_item(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        why: &'static str,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let inv = self.start(store, max, who, avs, used);
        inv.open.insert(item.to_string(), why);
    }

    /// `RemoveItem`: up to `n` of `item`; the number taken when known.
    #[allow(clippy::too_many_arguments)]
    pub fn remove(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        n: i64,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Result<i64, &'static str> {
        let inv = self.start(store, max, who, avs, used);
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if let Some(why) = inv.open.get(item) {
            return Err(why);
        }
        let have = inv.counts.get(item).copied().unwrap_or(0);
        let taken = have.min(n.max(0));
        let left = have - taken;
        if left == 0 {
            inv.counts.remove(item);
            inv.worn.remove(item);
            inv.worn_open.remove(item);
        } else {
            inv.counts.insert(item.to_string(), left);
        }
        Ok(taken)
    }

    /// `RemoveAllItems`: `who` holds nothing; what it held goes to `to`
    /// when one is given.
    pub fn remove_all(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        to: Option<&Holder>,
        mut avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let inv = std::mem::take(self.start(store, max, who, avs.as_deref_mut(), used));
        if let Some(to) = to {
            let t = self.start(store, max, to, avs, used);
            if let Some(why) = inv.all_open {
                if t.all_open.is_none() {
                    t.all_open = Some(why);
                }
            }
            for (k, n) in inv.counts {
                *t.counts.entry(k).or_default() += n;
            }
            for (k, why) in inv.open {
                t.open.insert(k, why);
            }
        }
    }

    /// `IsEquipped`: worn when the outfit or the run put it on; not worn
    /// when the holder holds none; otherwise open.
    pub fn is_worn(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Result<bool, &'static str> {
        let lost = self.lost_all || self.lost_items.contains(item);
        let inv = self.start(store, max, who, avs, used);
        if inv.worn.contains(item) {
            return Ok(true);
        }
        if lost {
            return Err(LOST);
        }
        if let Some(why) = inv.worn_open.get(item) {
            return Err(why);
        }
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if let Some(why) = inv.open.get(item) {
            return Err(why);
        }
        if inv.counts.get(item).copied().unwrap_or(0) <= 0 {
            return Ok(false);
        }
        Err("whether an actor wears an item it holds beyond its outfit is not established")
    }

    /// `EquipItem`: worn from now on; one is added when none is held; an
    /// armour takes off the worn armours sharing a BOD2 bit, a weapon the
    /// worn weapons.
    pub fn equip(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &FormKey,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let ik = bind::record_key(item);
        let sig = store.signature(item);
        let slots = |k: &str| -> Option<u32> {
            let f = crate::data::key_record(k)?;
            let r = store.raw(&f, &Budget::new(max)).ok()??;
            items::slots(&r).ok()?
        };
        let mine = if sig == Some(*b"ARMO") {
            slots(&ik)
        } else {
            None
        };
        let worn: Vec<String> = {
            let inv = self.start(store, max, who, avs, used);
            inv.worn.iter().cloned().collect()
        };
        let mut off = Vec::new();
        for w in worn {
            if w == ik {
                continue;
            }
            let ws = crate::data::key_record(&w).and_then(|f| store.signature(&f));
            match (sig, ws) {
                (Some(a), Some(b)) if a == *b"ARMO" && b == *b"ARMO" => {
                    if let (Some(m), Some(o)) = (mine, slots(&w)) {
                        if m & o != 0 {
                            off.push(w);
                        }
                    }
                }
                (Some(a), Some(b)) if a == *b"WEAP" && b == *b"WEAP" => off.push(w),
                _ => {}
            }
        }
        let inv = self.held.get_mut(&hkey(who)).expect("started above");
        for w in off {
            inv.worn.remove(&w);
        }
        if inv.all_open.is_none() && !inv.open.contains_key(&ik) {
            let n = inv.counts.entry(ik.clone()).or_default();
            if *n <= 0 {
                *n = 1;
            }
        }
        inv.worn_open.remove(&ik);
        inv.worn.insert(ik);
    }

    /// `UnequipItem`: not worn from now on.
    pub fn unequip(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let inv = self.start(store, max, who, avs, used);
        inv.worn.remove(item);
        inv.worn_open.remove(item);
    }

    /// The caller's count (`--set-item-count`, a situation's `item`).
    #[allow(clippy::too_many_arguments)]
    pub fn set_count(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        item: &str,
        n: i64,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) {
        let inv = self.start(store, max, who, avs, used);
        inv.open.remove(item);
        if n <= 0 {
            inv.counts.remove(item);
            inv.worn.remove(item);
        } else {
            inv.counts.insert(item.to_string(), n);
        }
    }

    /// An item's value and weight from its record (`None` for a type whose
    /// layout is not read).
    pub fn value_weight(
        &mut self,
        store: &Store,
        max: u64,
        item: &FormKey,
    ) -> Result<Option<ValueWeight>, &'static str> {
        if let Some(v) = self.stats.get(item) {
            return *v;
        }
        let got = store
            .raw(item, &Budget::new(max))
            .ok()
            .flatten()
            .ok_or("the item record could not be read")
            .and_then(|r| {
                items::value_weight(&r).map_err(|_| "the item's value and weight could not be read")
            });
        self.stats.insert(item.clone(), got);
        got
    }

    /// The weight `who` carries: the sum over what it holds of the count
    /// times the record's weight, worn items included
    /// (`inventory_carried_weight_v1`).
    pub fn carried_weight(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Result<f64, &'static str> {
        let inv = self.start(store, max, who, avs, used).clone();
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if !inv.open.is_empty() {
            return Err("an item's count is open");
        }
        let mut sum = 0.0f64;
        for (k, n) in &inv.counts {
            if *n <= 0 {
                continue;
            }
            let f = crate::data::key_record(k).ok_or("an item is not a record key")?;
            let vw = self
                .value_weight(store, max, &f)?
                .ok_or("an item's weight is not read for its type (a weapon among them)")?;
            sum += *n as f64 * f64::from(vw.weight);
        }
        used.insert(rules::INVENTORY_WEIGHT);
        Ok(sum)
    }

    /// What `who` holds, for reports: (counts, open items, all open).
    pub fn held(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Inv {
        self.start(store, max, who, avs, used).clone()
    }
}

/// The player's carried weight against the store's carry weight, for a
/// person or a report (a test aid; what the game does with the two is not
/// measured).
pub fn player_weight_line(
    inv: &mut Inventories,
    avs: &mut ActorValues,
    store: &Store,
    max: u64,
) -> String {
    let mut used = Used::new();
    let w = inv
        .carried_weight(
            store,
            max,
            &Holder::Player,
            avs.on.then_some(&mut *avs),
            &mut used,
        )
        .map_or_else(|why| format!("? ({why})"), |w| format!("{w}"));
    let c = match avs.roles.get(&crate::avstore::Role::CarryWeight).cloned() {
        Some(k) if avs.on => avs
            .value(store, max, &Holder::Player, &k, &mut used)
            .map_or("?".to_string(), |v| format!("{v}")),
        _ => "? (the actor-value store is off)".to_string(),
    };
    format!(
        "items (the model's answer, not the game's): carried weight {w}, carry weight {c}; what the game does when the first exceeds the second is not measured"
    )
}
