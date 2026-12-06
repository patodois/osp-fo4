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
//!   draw's number, mixed by SplitMix64's finaliser ([`mix`]), picks.
//!   Without a seed the items such a list could give
//!   are open (`GetItemCount` of them is not answered).
//! - **Left out** (answered with the reason): a templated actor base (which
//!   template slot gives the inventory is not established), a leveled
//!   actor base, a placed reference whose base holds no inventory, a list
//!   field whose meaning is not read (LVLM not zero, LVLG, LLKC, LVSG,
//!   ONAM, an entry's byte 10), the weight of a weapon (WEAP's layout is not
//!   read), what a container holds after a reset, what an actor wears
//!   beyond its outfit, and every effect of the weight carried
//!   (encumbrance is not measured).
//! - **IT1's readings** ([`Readings`], each off by default; `spec/items.md`,
//!   IT1): measured rules for an entry's byte 10, LVLG, LVLM on a use-all
//!   list of items, LLKC and ONAM, the ammo a listed weapon brings, a
//!   templated base without the inventory bit, and over-encumbrance; two
//!   pending variants for LVLM where IT1 could not decide, and a pending
//!   timing rule for `EquipItem`.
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
    "drawn by the declared random source (FNV-1a 64 of --item-leveled-seed, the holder, the list and the draw's number, mixed by SplitMix64's finaliser), not the game's draw";

/// LVLM's reading where IT1 could not decide (a use-all list whose
/// entries may give nothing), each a pending rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxCountOpen {
    /// `inventory_leveled_max_count_pick_first_v1`: M of the eligible
    /// entries picked uniformly, then given.
    PickFirst,
    /// `inventory_leveled_max_count_cap_after_v1`: every eligible entry
    /// given, then M of those that gave something kept, picked uniformly.
    CapAfter,
    /// `inventory_leveled_max_count_first_gave_v1` (found after C1's data;
    /// refuted by AM1 where an entry gives several forms): each eligible
    /// entry's chance rolled, then the first M that gave something kept, in
    /// record order.
    FirstGave,
    /// `inventory_leveled_max_count_first_forms_v1` (fitted after AM1's
    /// data, pending): M caps the distinct forms, not the entries; entries
    /// in record order until M forms are held, each round of an entry's
    /// list adding to a form held or taking a free place.
    FirstForms,
}

/// IT1's readings (`spec/items.md`, IT1), each behind its own switch, off
/// by default; with every one off the model is the item step's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Readings {
    /// `--item-entry-chance` (`inventory_leveled_entry_chance_it1_v1`).
    pub entry_chance: bool,
    /// `--item-list-global` (`inventory_leveled_global_it1_v1`).
    pub list_global: bool,
    /// `--item-list-max-count` (`inventory_leveled_max_count_first_it1_v1`).
    pub max_count: bool,
    /// `--item-list-max-count-open pick-first|cap-after|first-gave`
    /// (pending; with `max_count`).
    pub max_count_open: Option<MaxCountOpen>,
    /// `--item-list-fields-no-effect`
    /// (`inventory_leveled_keyword_chance_name_it1_v1`).
    pub fields_no_effect: bool,
    /// `--item-listed-weapon-ammo` (`inventory_listed_weapon_ammo_it1_v1`).
    pub weapon_ammo: bool,
    /// `--item-template-own`
    /// (`inventory_template_no_inventory_bit_own_it1_v1`).
    pub template_own: bool,
    /// `--item-equip-settle` (`inventory_equip_settles_within_second_v1`,
    /// pending).
    pub equip_settle: bool,
    /// `--item-over-encumbered` (`inventory_over_encumbered_it1_v1`).
    pub over_encumbered: bool,
    /// `--item-weapon-own-ammo` (`inventory_weapon_own_ammo_c1_v1`): in
    /// place of `weapon_ammo`'s every ammo count, the weapon's own ammo's.
    pub own_ammo: bool,
    /// `--item-template-inventory-own`
    /// (`inventory_template_inventory_bit_own_c1_v1`).
    pub template_inventory_own: bool,
    /// `--item-weapon-ammo-list` (AM1: `inventory_weapon_ammo_list_am1_v1`,
    /// `inventory_weapon_ammo_direct_one_draw_am1_v1`,
    /// `inventory_weapon_ammo_listed_two_draws_am1_v1`): a weapon given
    /// brings draws of its ammunition list (WEAP `LNAM`), in place of
    /// `own_ammo` and `weapon_ammo`.
    pub ammo_list: bool,
    /// `--item-list-max-count-first-gave` (AM1:
    /// `inventory_leveled_max_count_first_gave_am1_v1`, with `max_count`).
    pub max_count_first_gave: bool,
}

/// The switches of [`Readings`], each with its census words.
pub(crate) const READING_SWITCHES: [(&str, &str); 12] = [
    ("--item-entry-chance", "an LVLO entry's byte 10, b, is that entry's chance of nothing of b/100 when b is at most 100, ignored above (IT1, measured)"),
    ("--item-list-global", "a list's LVLG global's live value replaces its LVLD (IT1, measured)"),
    ("--item-list-max-count", "LVLM M on a use-all list whose eligible entries each give an item for certain gives the first M in record order (IT1, measured)"),
    ("--item-list-fields-no-effect", "LLKC and ONAM change no draw (IT1, measured)"),
    ("--item-listed-weapon-ammo", "a weapon a leveled list gives comes with ammo whose kind and count are not established: the holder's ammo counts are open (IT1; refuted by AM1: a weapon given directly brings ammo too)"),
    ("--item-template-own", "an actor base with a template whose template flags lack bit 0x100 holds its own entries and outfit (IT1, measured)"),
    ("--item-equip-settle", "an EquipItem's worn state is undetermined until 1 s of the run's clock has passed (pending)"),
    ("--item-over-encumbered", "the player is over-encumbered when the carried weight is greater than the carry weight, and walks at 92.5 units a second (IT1, measured)"),
    ("--item-weapon-own-ammo", "a weapon added to an inventory, directly or by a leveled list, comes with its own ammo (DNAM) in a count not established, a melee weapon (no ammo) with none: that ammo's count is open (C1; refuted by AM1: the ammo comes from the weapon's ammunition list, in the list's kind)"),
    ("--item-template-inventory-own", "an actor base with a template whose template flags hold bit 0x100 starts with its own entries and outfit, none of its template's; forms its record does not name are open (C1, measured on 2 actors)"),
    ("--item-weapon-ammo-list", "a weapon given comes with draws of its ammunition list (WEAP LNAM) in the kind the list gives: one draw a unit given directly, two a unit given by a leveled list; no LNAM, no ammo; the ammo of an actor's own directly held weapon, of an outfit's weapon, and of a weapon without an object template or whose list has the use-all flag stays open (AM1, measured)"),
    ("--item-list-max-count-first-gave", "LVLM M on a use-all list whose eligible entries each give at most one form, sharing none but with the last, rolls each entry's chance and keeps the first M that gave something, in record order (AM1, measured)"),
];

impl Readings {
    /// Takes the switches out of `a` (the stage sweep's, `cond_blockers`'
    /// and `quest_run`'s command lines).
    pub fn take(a: &mut Vec<String>) -> Result<Self, &'static str> {
        let mut r = Self::default();
        let mut flag = |name: &str| {
            let on = a.iter().any(|x| x == name);
            a.retain(|x| x != name);
            on
        };
        r.entry_chance = flag("--item-entry-chance");
        r.list_global = flag("--item-list-global");
        r.max_count = flag("--item-list-max-count");
        r.fields_no_effect = flag("--item-list-fields-no-effect");
        r.weapon_ammo = flag("--item-listed-weapon-ammo");
        r.template_own = flag("--item-template-own");
        r.equip_settle = flag("--item-equip-settle");
        r.over_encumbered = flag("--item-over-encumbered");
        r.own_ammo = flag("--item-weapon-own-ammo");
        r.template_inventory_own = flag("--item-template-inventory-own");
        r.ammo_list = flag("--item-weapon-ammo-list");
        r.max_count_first_gave = flag("--item-list-max-count-first-gave");
        if r.max_count_first_gave && !r.max_count {
            return Err("--item-list-max-count-first-gave needs --item-list-max-count");
        }
        if let Some(i) = a.iter().position(|x| x == "--item-list-max-count-open") {
            let usage = "--item-list-max-count-open pick-first|cap-after|first-gave|first-forms (with --item-list-max-count)";
            r.max_count_open = Some(match a.get(i + 1).map(String::as_str) {
                Some("pick-first") => MaxCountOpen::PickFirst,
                Some("cap-after") => MaxCountOpen::CapAfter,
                Some("first-gave") => MaxCountOpen::FirstGave,
                Some("first-forms") => MaxCountOpen::FirstForms,
                _ => return Err(usage),
            });
            a.drain(i..i + 2);
            if !r.max_count {
                return Err(usage);
            }
        }
        Ok(r)
    }
    /// Whether any reading is on.
    pub fn any(&self) -> bool {
        *self != Self::default()
    }
    /// The number of command-line words the readings took.
    pub fn words(&self) -> usize {
        [
            self.entry_chance,
            self.list_global,
            self.max_count,
            self.fields_no_effect,
            self.weapon_ammo,
            self.template_own,
            self.equip_settle,
            self.over_encumbered,
            self.own_ammo,
            self.template_inventory_own,
            self.ammo_list,
            self.max_count_first_gave,
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
            + 2 * usize::from(self.max_count_open.is_some())
    }
    /// The census lines of the switches on.
    pub fn census_lines(&self) -> Vec<String> {
        let on = [
            self.entry_chance,
            self.list_global,
            self.max_count,
            self.fields_no_effect,
            self.weapon_ammo,
            self.template_own,
            self.equip_settle,
            self.over_encumbered,
            self.own_ammo,
            self.template_inventory_own,
            self.ammo_list,
            self.max_count_first_gave,
        ];
        let mut out: Vec<String> = READING_SWITCHES
            .iter()
            .zip(on)
            .filter(|(_, o)| *o)
            .map(|((s, what), _)| format!("switch: {what} ({s})"))
            .collect();
        match self.max_count_open {
            Some(MaxCountOpen::PickFirst) => out.push("switch: LVLM M on a use-all list whose entries may give nothing gives M eligible entries picked uniformly by the declared source (refuted by AM1; --item-list-max-count-open pick-first)".into()),
            Some(MaxCountOpen::CapAfter) => out.push("switch: LVLM M on a use-all list whose entries may give nothing keeps M of the entries that gave something, picked uniformly by the declared source (refuted by AM1; --item-list-max-count-open cap-after)".into()),
            Some(MaxCountOpen::FirstGave) => out.push("switch: LVLM M on a use-all list whose entries may give nothing rolls each entry's chance, then keeps the first M entries that gave something, in record order (found after C1's data, refuted by AM1 where an entry gives several forms; --item-list-max-count-open first-gave)".into()),
            Some(MaxCountOpen::FirstForms) => out.push("switch: LVLM M on a use-all list whose entries may give nothing caps the distinct forms: entries in record order until M forms are held, each round of an entry adding to a form held or taking a free place (pending, fitted after AM1's data; --item-list-max-count-open first-forms)".into()),
            None => {}
        }
        out
    }
}

/// The ground speed of an over-encumbered player, units a second (IT1: 10
/// segments at 92.5 with the carried weight one unit over; M1's walk speed
/// is 92.6).
pub const OVER_ENCUMBERED_SPEED: f64 = 92.5;

/// The reason a listed weapon's ammo gives (`--item-listed-weapon-ammo`).
pub const AMMO_OPEN: &str =
    "a weapon a leveled list gave comes with ammo whose kind and count are not established (IT1)";

/// The reason the own ammo of a weapon added gives
/// (`--item-weapon-own-ammo`).
pub const OWN_AMMO: &str = "a weapon added comes with its own ammo in a count not established (C1)";
/// The reason the own ammo of a weapon the holder starts with gives
/// (`--item-weapon-own-ammo`): C1 measured weapons added, not a base's.
pub const OWN_AMMO_START: &str =
    "a weapon the holder's record gives may come with its own ammo: C1 measured weapons added, not those a holder starts with";
/// The reason a weapon whose ammo is not read gives
/// (`--item-weapon-own-ammo`): every ammo count is open.
pub const OWN_AMMO_UNREAD: &str =
    "a weapon added comes with ammo and its ammo is not read (a templated weapon or an unreadable DNAM)";
/// The reason the ammo of a weapon an actor's own record holds directly
/// gives (`--item-weapon-ammo-list`, `inventory_weapon_ammo_actor_own_v1`).
pub const AMMO_ACTOR_OWN: &str =
    "the ammo of a weapon an actor's own record holds directly is not settled: one draw of its ammunition list fits AM1 poorly (pending)";
/// The reason the ammo of a weapon an outfit gives gives
/// (`--item-weapon-ammo-list`): AM1 measured record entries and gifts.
pub const AMMO_OUTFIT: &str =
    "the ammo of a weapon an outfit gives is not measured (AM1 measured the records' entries and gifts)";
/// The reason the ammo of a weapon without an object template, or whose
/// ammunition list has the use-all flag, gives (`--item-weapon-ammo-list`,
/// `inventory_weapon_ammo_use_all_untemplated_v1`).
pub const AMMO_USE_ALL: &str =
    "a weapon without an object template, or whose ammunition list has the use-all flag: AM1's one such weapon gave no ammo, the cause not separable (pending)";
/// The reason a weapon whose ammunition list is not read gives
/// (`--item-weapon-ammo-list`): every ammo count is open.
pub const AMMO_LIST_UNREAD: &str =
    "a weapon added whose ammunition list (LNAM) could not be read, or names no leveled item list";
/// The reason the ammo of a list entry giving more than one of a weapon
/// gives (`--item-weapon-ammo-list`): AM1's listed weapons were count 1.
pub const AMMO_LISTED_COUNT: &str =
    "a list entry gives more than one of a weapon: AM1 measured listed weapons of count 1 only (pending)";
/// Whether a reason is one of the weapon ammo opens (an entry that gave a
/// weapon still gave something).
fn is_own_ammo(why: &str) -> bool {
    why == OWN_AMMO
        || why == OWN_AMMO_START
        || why == AMMO_ACTOR_OWN
        || why == AMMO_OUTFIT
        || why == AMMO_USE_ALL
        || why == AMMO_LISTED_COUNT
}

/// The reason the forms a templated base's records do not name give
/// (`--item-template-inventory-own`).
pub const TEMPLATE_OTHERS: &str =
    "a templated actor base with the inventory bit: C1 found forms neither its record nor its template names";

/// The reason a worn state within a second of `EquipItem` gives
/// (`--item-equip-settle`).
pub const SETTLING: &str =
    "the worn state settles within 1 s of EquipItem and that second has not passed (pending)";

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
    /// Every ammo count is open, with the reason (a listed weapon brought
    /// ammo, `--item-listed-weapon-ammo`), but those the caller set.
    pub ammo_open: Option<&'static str>,
    /// Ammo items whose count the caller set after their ammo opened.
    pub ammo_set: BTreeSet<String>,
    /// The count of every item not in `named` is open, with the reason (a
    /// templated base with the inventory bit, `--item-template-inventory-own`:
    /// C1 found forms neither record names).
    pub others_open: Option<&'static str>,
    /// Items whose count stays known under `others_open`: those the
    /// holder's own record names and those the caller set.
    pub named: BTreeSet<String>,
    /// Draws of a weapon's ammunition list given to the holder
    /// (`--item-weapon-ammo-list`), for reports.
    pub ammo_draws: u64,
}

impl Inv {
    /// Why `item`'s count is open under `others_open`, if it is.
    fn other(&self, item: &str) -> Option<&'static str> {
        self.others_open.filter(|_| !self.named.contains(item))
    }
}

/// The model (kept in `crate::runstate::RunState`).
#[derive(Debug, Default, Clone)]
pub struct Inventories {
    /// Set when the measured preset holds the model's start
    /// (`inventory_start_records_v1`, pending): every inventory is open,
    /// for that reason (`crate::preset`).
    pub preset: Option<&'static str>,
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
    /// IT1's readings (`Readings`), off by default.
    pub readings: Readings,
    /// Globals' values the run set (`--global-values`), by record key, for
    /// LVLG's live value; the caller keeps them current.
    pub live_globals: BTreeMap<String, f32>,
    /// Globals the run set to an undetermined value.
    pub open_globals: BTreeSet<String>,
    /// The run's present second (the caller keeps it current), for
    /// `--item-equip-settle`.
    pub now: f64,
    /// When `EquipItem` changed (holder, item)'s worn state.
    settling: BTreeMap<(String, String), f64>,
    /// The player's over-encumbered state (`--item-over-encumbered`) as the
    /// run last read it: `None` with the switch off.
    pub burden: Option<Result<bool, &'static str>>,
    /// Whether a holder's start is being read (a weapon given then is the
    /// record's, not one added).
    starting: bool,
    /// Whether the start being read is an actor's (the player's included).
    start_actor: bool,
    /// Whether the start's outfit is being given.
    outfit: bool,
}

/// How LVLM caps a use-all list in one round.
#[derive(Debug, Clone, Copy)]
enum Cap {
    All,
    First(usize),
    Pick(usize),
    After(usize),
    FirstGave(usize),
    FirstForms(usize),
}

/// The reason a list field the model does not read gives.
pub const UNREAD_FIELD: &str =
    "the list carries a field whose meaning is not read (LVLM not zero, LVLG, LLKC, LVSG or ONAM)";
/// The reason a list with LVSG gives under IT1's readings.
pub const LVSG_OPEN: &str =
    "the list carries LVSG (an epic-chance global): IT1 left its effect unexplained";
/// The reason LVLM gives on a use-all list whose entries may give nothing
/// without a pending variant chosen.
pub const LVLM_OPEN: &str =
    "LVLM on a use-all list whose entries may give nothing, outside the measured first-gave (--item-list-max-count-first-gave): AM1 rejected pick-first and cap-after, and lists with an entry of several forms fit no rule written before its run (--item-list-max-count-open)";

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

/// The 64-bit finaliser of SplitMix64 (Steele, Lea and Flood, 2014; the
/// constants of Stafford's variant 13, public domain), written from the
/// published algorithm: a bijection on 64 bits after which every output bit
/// depends on every input bit. FNV-1a alone does not give that: its lowest
/// bit is the parity of the input bytes' lowest bits, so a pick `% 2`
/// followed the draw number's parity, and its low bits depend only on the
/// inputs' low bits.
pub fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The declared source's number for one draw: FNV-1a 64 of the seed, the
/// holder's key, the list's key and the draw's number, then `what` (an
/// entry pick or a chance roll), mixed by [`mix`]. A pick is the number
/// modulo the choices, a roll the number modulo 100.
pub fn draw(seed: u64, holder: &str, list: &str, n: u64, what: &str) -> u64 {
    mix(draw_unmixed(seed, holder, list, n, what))
}

/// The hash [`draw`] mixes: the source before `seeded-draws`, kept so the
/// tests can show why it was replaced.
pub(crate) fn draw_unmixed(seed: u64, holder: &str, list: &str, n: u64, what: &str) -> u64 {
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
/// The ACBS template flag IT1 names the inventory bit: a templated base
/// without it holds its own entries (`--item-template-own`).
pub const TEMPLATE_INVENTORY_BIT: u16 = 0x100;
/// The reason a templated base with the inventory bit gives.
pub const TEMPLATED_INVENTORY: &str =
    "a templated actor base whose template flags hold the inventory bit (0x100): what its template gives is not measured";
/// The reason a templated base with no template flag gives.
pub const TEMPLATED_NO_FLAGS: &str =
    "a templated actor base with no template flag set: what its template gives is not established";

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
        if let (Some(why), false) = (self.preset, self.held.contains_key(&k)) {
            let inv = Inv {
                all_open: Some(why),
                ..Inv::default()
            };
            self.held.insert(k.clone(), inv);
        }
        if !self.held.contains_key(&k) {
            self.starting = true;
            let inv = self.read_start(store, max, who, avs, used);
            self.starting = false;
            self.start_actor = false;
            self.outfit = false;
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
        self.start_actor = actor;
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
                    let rd = self.readings;
                    if !rd.template_own && !rd.template_inventory_own {
                        return all_open(TEMPLATED);
                    }
                    let flags = fo4_plugin::stats::ActorLevel::decode(&r, store.order(), plugin)
                        .ok()
                        .flatten()
                        .map(|a| a.template_flags);
                    match flags {
                        Some(f) if f != 0 && f & TEMPLATE_INVENTORY_BIT == 0 => {
                            if !rd.template_own {
                                return all_open(TEMPLATED);
                            }
                            used.insert(rules::INVENTORY_TEMPLATE_OWN);
                        }
                        Some(f) if f & TEMPLATE_INVENTORY_BIT != 0 => {
                            if !rd.template_inventory_own {
                                return all_open(if rd.template_own {
                                    TEMPLATED_INVENTORY
                                } else {
                                    TEMPLATED
                                });
                            }
                            used.insert(rules::INVENTORY_TEMPLATE_INVENTORY_OWN_C1);
                            inv.others_open = Some(TEMPLATE_OTHERS);
                        }
                        Some(_) if rd.template_own => return all_open(TEMPLATED_NO_FLAGS),
                        Some(_) => return all_open(TEMPLATED),
                        None if rd.template_own => {
                            return all_open("a templated actor base whose ACBS could not be read")
                        }
                        None => return all_open(TEMPLATED),
                    }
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
                self.outfit = true;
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
                self.outfit = false;
            }
        }
        if inv.others_open.is_some() {
            inv.named = inv.counts.keys().chain(inv.open.keys()).cloned().collect();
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
                if self.readings.ammo_list {
                    if s == *b"WEAP" && n > 0 {
                        self.ammo_list(store, max, inv, holder, item, n, level, depth, used);
                    }
                } else if self.readings.own_ammo {
                    if s == *b"WEAP" && n > 0 {
                        self.own_ammo(store, max, inv, item, depth, used);
                    }
                // A weapon a list gives brings ammo (IT1); a weapon given
                // directly does not (IT1's AddItem of a weapon).
                } else if self.readings.weapon_ammo && s == *b"WEAP" && depth > 0 && n > 0 {
                    used.insert(rules::INVENTORY_LISTED_WEAPON_AMMO);
                    inv.ammo_open = Some(AMMO_OPEN);
                    inv.ammo_set.clear();
                }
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

    /// A weapon given brings its own ammo (`--item-weapon-own-ammo`, C1): the
    /// count of the AMMO its DNAM names is open; a melee weapon (no ammo)
    /// brings none; a weapon whose ammo is not read opens every ammo count.
    fn own_ammo(
        &mut self,
        store: &Store,
        max: u64,
        inv: &mut Inv,
        weapon: &FormKey,
        depth: usize,
        used: &mut Used,
    ) {
        let b = Budget::new(max);
        let w = store
            .raw_with_plugin(weapon, &b)
            .ok()
            .flatten()
            .and_then(|(r, p)| fo4_plugin::damage::Weapon::decode(&r, store.order(), p, &b).ok());
        used.insert(rules::INVENTORY_WEAPON_OWN_AMMO_C1);
        match w {
            Some(w) if !w.templated => {
                if let Some(a) = w.ammo {
                    let why = if self.starting && depth == 0 {
                        OWN_AMMO_START
                    } else {
                        OWN_AMMO
                    };
                    inv.open.insert(bind::record_key(&a), why);
                }
            }
            _ => {
                inv.ammo_open = Some(OWN_AMMO_UNREAD);
                inv.ammo_set.clear();
            }
        }
    }

    /// A weapon given brings draws of its ammunition list (LNAM) in the kind
    /// the list gives, not its DNAM ammo (`--item-weapon-ammo-list`, AM1,
    /// `results/am1-windows-2026-12-06.json`): one draw per unit given
    /// directly (to a container, the player or an actor, or held directly
    /// in a container's record), two independent draws per weapon a list
    /// gives (a gift, an actor's or a container's start); no LNAM, no ammo.
    /// The cases AM1 did not settle open the list's forms with a reason.
    #[allow(clippy::too_many_arguments)]
    fn ammo_list(
        &mut self,
        store: &Store,
        max: u64,
        inv: &mut Inv,
        holder: &str,
        weapon: &FormKey,
        n: i64,
        level: Option<i32>,
        depth: usize,
        used: &mut Used,
    ) {
        let b = Budget::new(max);
        let read = store
            .raw_with_plugin(weapon, &b)
            .ok()
            .flatten()
            .and_then(|(r, p)| items::weapon_ammo_list(&r, store.order(), p).ok());
        let unread = |inv: &mut Inv| {
            inv.ammo_open = Some(AMMO_LIST_UNREAD);
            inv.ammo_set.clear();
        };
        let Some(w) = read else {
            return unread(inv);
        };
        used.insert(rules::INVENTORY_WEAPON_AMMO_LIST_AM1);
        let Some(list) = w.list else {
            return;
        };
        if store.signature(&list) != Some(*b"LVLI") {
            return unread(inv);
        }
        let Ok(l) = self.list(store, max, &list) else {
            return unread(inv);
        };
        let pending = if self.outfit {
            Some(AMMO_OUTFIT)
        } else if self.starting && depth == 0 && self.start_actor {
            used.insert(rules::INVENTORY_WEAPON_AMMO_ACTOR_OWN);
            Some(AMMO_ACTOR_OWN)
        } else if !w.templated || l.flags.unwrap_or(0) & items::LVLF_USE_ALL != 0 {
            used.insert(rules::INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED);
            Some(AMMO_USE_ALL)
        } else if depth > 0 && n > 1 {
            Some(AMMO_LISTED_COUNT)
        } else {
            None
        };
        if let Some(why) = pending {
            let mut forms = BTreeSet::new();
            if self
                .possible(store, max, &list, depth + 1, &mut forms)
                .is_err()
            {
                return unread(inv);
            }
            for f in forms {
                inv.open.insert(f, why);
            }
            return;
        }
        let per = if depth == 0 {
            used.insert(rules::INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1);
            1
        } else {
            used.insert(rules::INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1);
            2
        };
        let draws = n.saturating_mul(per);
        if draws > MAX_DRAWS {
            let mut forms = BTreeSet::new();
            let _ = self.possible(store, max, &list, depth + 1, &mut forms);
            for f in forms {
                inv.open
                    .insert(f, "more draws than the model makes at once");
            }
            return;
        }
        for _ in 0..draws {
            self.give_list(store, max, inv, holder, &list, 1, level, depth + 1, used);
        }
        inv.ammo_draws += draws as u64;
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
        let rd = self.readings;
        let lvlm = l.lvlm.unwrap_or(0);
        if !(rd.entry_chance || rd.list_global || rd.max_count || rd.fields_no_effect) {
            if lvlm != 0 || l.global.is_some() || !l.unread_fields.is_empty() {
                return undecided(inv, UNREAD_FIELD);
            }
        } else {
            if l.unread_fields.contains(&"LVSG") {
                return undecided(inv, LVSG_OPEN);
            }
            let named = l.unread_fields.iter().any(|f| *f == "LLKC" || *f == "ONAM");
            if (lvlm != 0 && !rd.max_count)
                || (l.global.is_some() && !rd.list_global)
                || (named && !rd.fields_no_effect)
            {
                return undecided(inv, UNREAD_FIELD);
            }
            if named {
                used.insert(rules::INVENTORY_FIELDS_NO_EFFECT);
            }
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
        if !rd.entry_chance && eligible.iter().any(|e| e.unread[2] != 0) {
            return undecided(inv, "an entry's byte 10 is not zero and is not read");
        }
        let each = flags & items::LVLF_EACH != 0;
        let (rounds, mult) = if each { (times, 1) } else { (1, times) };
        if rounds > MAX_DRAWS {
            return undecided(inv, "more draws than the model makes at once");
        }
        let none = match (&l.global, rd.list_global) {
            (Some(g), true) => match self.global_now(store, max, g) {
                Ok(v) => {
                    used.insert(rules::INVENTORY_LIST_GLOBAL);
                    v
                }
                Err(why) => return undecided(inv, why),
            },
            _ => l.chance_none.unwrap_or(0),
        };
        let use_all = flags & items::LVLF_USE_ALL != 0;
        let lk = bind::record_key(list);
        // Each eligible entry: its item, count and own chance of nothing
        // (byte 10 at most 100 with `--item-entry-chance`; 0 otherwise).
        let eligible: Vec<(Option<FormKey>, i64, u8)> = eligible
            .iter()
            .map(|e| {
                let b = e.unread[2];
                let chance = if rd.entry_chance && b <= 100 { b } else { 0 };
                (e.item.clone(), i64::from(e.count), chance)
            })
            .collect();
        if eligible.iter().any(|e| e.2 != 0) {
            used.insert(rules::INVENTORY_ENTRY_CHANCE);
        }
        // LVLM (with `--item-list-max-count`; checked above otherwise).
        let cap = if lvlm == 0 {
            Cap::All
        } else if !use_all {
            return undecided(
                inv,
                "LVLM on a list that does not give every entry (LVLF bit 2 clear): IT1 measured LVLM only with it set",
            );
        } else if usize::from(lvlm) >= eligible.len() {
            used.insert(rules::INVENTORY_MAX_COUNT_FIRST);
            Cap::All
        } else if eligible.iter().all(|(item, count, chance)| {
            *count > 0
                && *chance == 0
                && item
                    .as_ref()
                    .and_then(|i| store.signature(i))
                    .is_some_and(|s| ITEM_TYPES.contains(&&s))
        }) {
            used.insert(rules::INVENTORY_MAX_COUNT_FIRST);
            Cap::First(usize::from(lvlm))
        } else if rd.max_count_first_gave
            && self.first_gave_scope(store, max, &eligible, usize::from(lvlm), depth)
        {
            used.insert(rules::INVENTORY_MAX_COUNT_FIRST_GAVE_AM1);
            Cap::FirstGave(usize::from(lvlm))
        } else {
            match rd.max_count_open {
                Some(MaxCountOpen::FirstForms) => {
                    used.insert(rules::INVENTORY_MAX_COUNT_FIRST_FORMS);
                    Cap::FirstForms(usize::from(lvlm))
                }
                Some(MaxCountOpen::PickFirst) => {
                    used.insert(rules::INVENTORY_MAX_COUNT_PICK_FIRST);
                    Cap::Pick(usize::from(lvlm))
                }
                Some(MaxCountOpen::CapAfter) => {
                    used.insert(rules::INVENTORY_MAX_COUNT_CAP_AFTER);
                    Cap::After(usize::from(lvlm))
                }
                Some(MaxCountOpen::FirstGave) => {
                    used.insert(rules::INVENTORY_MAX_COUNT_FIRST_GAVE);
                    Cap::FirstGave(usize::from(lvlm))
                }
                None => return undecided(inv, LVLM_OPEN),
            }
        };
        for _ in 0..rounds {
            if none >= 100 {
                continue;
            }
            let needs_pick = !use_all && eligible.len() > 1;
            let chance_roll = eligible.iter().any(|e| (1..100).contains(&e.2));
            let n = if none > 0
                || needs_pick
                || chance_roll
                || matches!(cap, Cap::Pick(_) | Cap::After(_))
            {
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
            let picked: Vec<usize> = if use_all {
                match cap {
                    Cap::First(m) => (0..m).collect(),
                    Cap::Pick(m) => {
                        let (seed, no) = n.expect("a pick has a number");
                        used.insert(rules::INVENTORY_DRAW_SEEDED);
                        self.choose(seed, holder, &lk, no, eligible.len(), m, "max count pick")
                    }
                    Cap::All | Cap::After(_) | Cap::FirstGave(_) | Cap::FirstForms(_) => {
                        (0..eligible.len()).collect()
                    }
                }
            } else if eligible.len() <= 1 {
                (0..eligible.len()).collect()
            } else {
                let (seed, no) = n.expect("a pick has a number");
                used.insert(rules::INVENTORY_DRAW_SEEDED);
                let i = (draw(seed, holder, &lk, no, "pick") % eligible.len() as u64) as usize;
                self.draws.push(format!(
                    "{holder} {lk} draw {no}: entry {} of {} ({SOURCE_WORDS})",
                    i + 1,
                    eligible.len()
                ));
                vec![i]
            };
            if let Cap::FirstForms(m) = cap {
                let args = (holder, lk.as_str(), mult, n, level, depth);
                if let Err(why) = self.first_forms(store, max, inv, &eligible, m, args, used) {
                    return undecided(inv, why);
                }
                continue;
            }
            let mut gave: Vec<Inv> = Vec::new();
            for i in picked {
                let (item, count, chance) = eligible[i].clone();
                if self.entry_nothing(chance, n, holder, &lk, i, used) {
                    continue;
                }
                let Some(item) = item else {
                    inv.all_open = Some("a leveled entry names no record");
                    continue;
                };
                if matches!(cap, Cap::After(_) | Cap::FirstGave(_)) {
                    let mut part = Inv::default();
                    self.give(
                        store,
                        max,
                        &mut part,
                        holder,
                        &item,
                        count.saturating_mul(mult),
                        Some(level),
                        depth + 1,
                        used,
                    );
                    if part.all_open.is_some() || part.open.values().any(|w| !is_own_ammo(w)) {
                        return undecided(
                            inv,
                            "LVLM cap-after or first-gave: whether an entry gave something is open",
                        );
                    }
                    if part.counts.values().any(|c| *c > 0) {
                        gave.push(part);
                    }
                } else {
                    self.give(
                        store,
                        max,
                        inv,
                        holder,
                        &item,
                        count.saturating_mul(mult),
                        Some(level),
                        depth + 1,
                        used,
                    );
                }
            }
            if let Cap::After(m) | Cap::FirstGave(m) = cap {
                let keep: Vec<usize> = if gave.len() <= m {
                    (0..gave.len()).collect()
                } else if let Cap::FirstGave(_) = cap {
                    (0..m).collect()
                } else {
                    let (seed, no) = n.expect("a cap has a number");
                    used.insert(rules::INVENTORY_DRAW_SEEDED);
                    self.choose(seed, holder, &lk, no, gave.len(), m, "max count keep")
                };
                for i in keep {
                    let part = &gave[i];
                    for (k, c) in &part.counts {
                        *inv.counts.entry(k.clone()).or_default() += c;
                    }
                    for (k, why) in &part.open {
                        inv.open.insert(k.clone(), why);
                    }
                    if part.ammo_open.is_some() {
                        inv.ammo_open = part.ammo_open;
                        inv.ammo_set.clear();
                    }
                }
            }
        }
    }

    /// Whether a use-all LVLM list is within AM1's measured first-gave
    /// (`--item-list-max-count-first-gave`,
    /// `inventory_leveled_max_count_first_gave_am1_v1`): every eligible
    /// entry gives at most one form (an item other than a weapon, or a list
    /// of count 1 without the use-all flag whose entries all do), and, with
    /// M above 1, no form two entries could give is shared but with the last
    /// entry (where reading M as entries or as forms gives the same draw).
    fn first_gave_scope(
        &mut self,
        store: &Store,
        max: u64,
        eligible: &[(Option<FormKey>, i64, u8)],
        m: usize,
        depth: usize,
    ) -> bool {
        let mut forms: Vec<BTreeSet<String>> = Vec::new();
        for (item, count, _) in eligible {
            let Some(item) = item else { return false };
            if !self.one_form(store, max, item, *count, depth + 1) {
                return false;
            }
            let mut f = BTreeSet::new();
            if store.signature(item) == Some(*b"LVLI") {
                if self.possible(store, max, item, depth + 1, &mut f).is_err() {
                    return false;
                }
            } else {
                f.insert(bind::record_key(item));
            }
            forms.push(f);
        }
        if m > 1 {
            let before_last = forms.len().saturating_sub(1);
            for i in 0..before_last {
                for j in i + 1..before_last {
                    if !forms[i].is_disjoint(&forms[j]) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Whether an entry of `count` of `item` gives at most one form.
    fn one_form(
        &mut self,
        store: &Store,
        max: u64,
        item: &FormKey,
        count: i64,
        depth: usize,
    ) -> bool {
        match store.signature(item) {
            Some(s) if s == *b"LVLI" => {
                if count != 1 || depth > MAX_DEPTH {
                    return false;
                }
                let Ok(l) = self.list(store, max, item) else {
                    return false;
                };
                if l.flags.unwrap_or(0) & items::LVLF_USE_ALL != 0 {
                    return false;
                }
                l.entries.iter().all(|e| {
                    e.item.as_ref().is_some_and(|i| {
                        self.one_form(store, max, i, i64::from(e.count), depth + 1)
                    })
                })
            }
            Some(s) => s != *b"WEAP" && ITEM_TYPES.contains(&&s),
            None => false,
        }
    }

    /// One round of a use-all LVLM list read as AM1's distinct-forms fit
    /// (`--item-list-max-count-open first-forms`,
    /// `inventory_leveled_max_count_first_forms_v1`, pending, found after
    /// AM1's data): entries in record order, each with its chance of
    /// nothing, until the round's result holds M forms; a nested list's
    /// entry of count N is N rounds of it; a form joins the result when it
    /// is there already or a place is free, else it is dropped.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn first_forms(
        &mut self,
        store: &Store,
        max: u64,
        inv: &mut Inv,
        eligible: &[(Option<FormKey>, i64, u8)],
        m: usize,
        (holder, lk, mult, n, level, depth): (&str, &str, i64, Option<(u64, u64)>, i32, usize),
        used: &mut Used,
    ) -> Result<(), &'static str> {
        const OPEN: &str = "LVLM first-forms: which forms an entry gave is open";
        let mut result: BTreeMap<String, i64> = BTreeMap::new();
        for (i, (item, count, chance)) in eligible.iter().enumerate() {
            if result.len() >= m {
                break;
            }
            if self.entry_nothing(*chance, n, holder, lk, i, used) {
                continue;
            }
            let Some(item) = item else {
                return Err("a leveled entry names no record");
            };
            let total = count.saturating_mul(mult);
            let (rounds, each) = if store.signature(item) == Some(*b"LVLI") {
                (total, 1)
            } else {
                (1, total)
            };
            if rounds > MAX_DRAWS {
                return Err("more draws than the model makes at once");
            }
            for _ in 0..rounds {
                let mut part = Inv::default();
                self.give(
                    store,
                    max,
                    &mut part,
                    holder,
                    item,
                    each,
                    Some(level),
                    depth + 1,
                    used,
                );
                if part.all_open.is_some() || !part.open.is_empty() || part.ammo_open.is_some() {
                    return Err(OPEN);
                }
                let forms: Vec<(String, i64)> =
                    part.counts.into_iter().filter(|(_, c)| *c > 0).collect();
                let weapon = forms.iter().any(|(k, _)| {
                    crate::data::key_record(k).and_then(|f| store.signature(&f)) == Some(*b"WEAP")
                });
                let new = forms
                    .iter()
                    .filter(|(k, _)| !result.contains_key(k))
                    .count();
                if weapon || (new > 1 && new > m - result.len()) {
                    return Err(OPEN);
                }
                for (k, c) in forms {
                    if result.contains_key(&k) || result.len() < m {
                        *result.entry(k).or_default() += c;
                    }
                }
            }
        }
        for (k, c) in result {
            *inv.counts.entry(k).or_default() += c;
        }
        Ok(())
    }

    /// An entry's own chance of nothing (`--item-entry-chance`): 0 gives,
    /// 100 never gives, between them the declared source rolls.
    fn entry_nothing(
        &mut self,
        chance: u8,
        n: Option<(u64, u64)>,
        holder: &str,
        lk: &str,
        i: usize,
        used: &mut Used,
    ) -> bool {
        if chance == 0 {
            return false;
        }
        if chance >= 100 {
            return true;
        }
        let Some((seed, no)) = n else {
            return false;
        };
        used.insert(rules::INVENTORY_DRAW_SEEDED);
        let roll = draw(seed, holder, lk, no, &format!("entry {i}")) % 100;
        let nothing = roll < u64::from(chance);
        self.draws.push(format!(
            "{holder} {lk} draw {no}: entry {} chance of nothing {chance}, roll {roll}: {} ({SOURCE_WORDS})",
            i + 1,
            if nothing { "nothing" } else { "something" }
        ));
        nothing
    }

    /// `m` of `n` indices picked uniformly without replacement by the
    /// declared source, in index order.
    #[allow(clippy::too_many_arguments)]
    fn choose(
        &mut self,
        seed: u64,
        holder: &str,
        lk: &str,
        no: u64,
        n: usize,
        m: usize,
        what: &str,
    ) -> Vec<usize> {
        let mut pool: Vec<usize> = (0..n).collect();
        let mut out = Vec::new();
        for j in 0..m.min(n) {
            let k =
                (draw(seed, holder, lk, no, &format!("{what} {j}")) % pool.len() as u64) as usize;
            out.push(pool.remove(k));
        }
        out.sort_unstable();
        self.draws.push(format!(
            "{holder} {lk} draw {no}: {what}, {} of {n}: entries {} ({SOURCE_WORDS})",
            out.len(),
            out.iter()
                .map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        out
    }

    /// A list global's live value as a chance of nothing
    /// (`--item-list-global`): the run's value when it set one
    /// (`--global-values`), else the record's, rounded and held to 0 to
    /// 100.
    fn global_now(&self, store: &Store, max: u64, g: &FormKey) -> Result<u8, &'static str> {
        let k = bind::record_key(g);
        if self.open_globals.contains(&k) {
            return Err("the list's global was set to an undetermined value");
        }
        let v = match self.live_globals.get(&k) {
            Some(v) => *v,
            None => crate::data::global_fltv(store, g, max)
                .map_err(|_| "the list's global's stored value could not be read")?,
        };
        let r = v.round();
        if !r.is_finite() {
            return Err("the list's global's value is not finite");
        }
        Ok(r.clamp(0.0, 100.0) as u8)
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
        let ammo = store.signature(&ik) == Some(*b"AMMO");
        let inv = self.start(store, max, who, avs, used);
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if let Some(why) = inv.open.get(item) {
            return Err(why);
        }
        if let Some(why) = inv.other(item) {
            return Err(why);
        }
        if let (true, Some(why)) = (ammo, inv.ammo_open) {
            if !inv.ammo_set.contains(item) {
                return Err(why);
            }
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
        let ammo =
            crate::data::key_record(item).and_then(|f| store.signature(&f)) == Some(*b"AMMO");
        let inv = self.start(store, max, who, avs, used);
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if let Some(why) = inv.open.get(item) {
            return Err(why);
        }
        if let Some(why) = inv.other(item) {
            return Err(why);
        }
        if let (true, Some(why)) = (ammo, inv.ammo_open) {
            if !inv.ammo_set.contains(item) {
                return Err(why);
            }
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
            if let Some(why) = inv.others_open {
                if t.others_open.is_none() {
                    t.named = t.counts.keys().chain(t.open.keys()).cloned().collect();
                    t.others_open = Some(why);
                }
                t.named.extend(inv.named.iter().cloned());
            }
            for (k, n) in inv.counts {
                t.named.insert(k.clone());
                *t.counts.entry(k).or_default() += n;
            }
            for (k, why) in inv.open {
                t.open.insert(k, why);
            }
            if inv.ammo_open.is_some() {
                t.ammo_open = inv.ammo_open;
                t.ammo_set.clear();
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
        let settling = self.readings.equip_settle
            && self
                .settling
                .get(&(hkey(who), item.to_string()))
                .is_some_and(|t| self.now - t < 1.0);
        let inv = self.start(store, max, who, avs, used);
        if settling {
            used.insert(rules::INVENTORY_EQUIP_SETTLE);
            return Err(SETTLING);
        }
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
        if let Some(why) = inv.other(item) {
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
        if self.readings.equip_settle {
            used.insert(rules::INVENTORY_EQUIP_SETTLE);
            for w in off.iter().chain(std::iter::once(&ik)) {
                self.settling.insert((hkey(who), w.clone()), self.now);
            }
        }
        let inv = self.held.get_mut(&hkey(who)).expect("started above");
        for w in off {
            inv.worn.remove(&w);
        }
        if inv.all_open.is_none() && !inv.open.contains_key(&ik) && inv.other(&ik).is_none() {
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
        if inv.others_open.is_some() {
            inv.named.insert(item.to_string());
        }
        if inv.ammo_open.is_some() {
            inv.ammo_set.insert(item.to_string());
        }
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
        if let Some(why) = inv.others_open {
            return Err(why);
        }
        if let Some(why) = inv.ammo_open {
            return Err(why);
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

    /// The value `who` holds: the sum over what it holds of the count times
    /// the record's value, open as [`Inventories::carried_weight`] is. For a
    /// container never opened IT1 found the game's weight and value equal
    /// to these sums over the record's fixed entries
    /// (`inventory_unopened_container_sums_it1_v1`).
    pub fn held_value(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        avs: Option<&mut ActorValues>,
        used: &mut Used,
    ) -> Result<i64, &'static str> {
        let inv = self.start(store, max, who, avs, used).clone();
        if let Some(why) = inv.all_open {
            return Err(why);
        }
        if !inv.open.is_empty() {
            return Err("an item's count is open");
        }
        if let Some(why) = inv.others_open {
            return Err(why);
        }
        if let Some(why) = inv.ammo_open {
            return Err(why);
        }
        let mut sum = 0i64;
        for (k, n) in &inv.counts {
            if *n <= 0 {
                continue;
            }
            let f = crate::data::key_record(k).ok_or("an item is not a record key")?;
            let vw = self
                .value_weight(store, max, &f)?
                .ok_or("an item's value is not read for its type (a weapon among them)")?;
            sum = sum.saturating_add(n.saturating_mul(i64::from(vw.value)));
        }
        Ok(sum)
    }

    /// The player's over-encumbered state (`--item-over-encumbered`,
    /// `inventory_over_encumbered_it1_v1`): the carried weight greater than
    /// the store's carry weight; equal is not over.
    pub fn player_over(
        &mut self,
        store: &Store,
        max: u64,
        avs: &mut ActorValues,
        used: &mut Used,
    ) -> Result<bool, &'static str> {
        if !avs.on {
            return Err("the actor-value store is off: the carry weight is not known");
        }
        let w = self.carried_weight(store, max, &Holder::Player, Some(&mut *avs), used)?;
        let k = avs
            .roles
            .get(&crate::avstore::Role::CarryWeight)
            .cloned()
            .ok_or("the carry weight's record is not named (--actor-value-role carry-weight)")?;
        let c = avs.value(store, max, &Holder::Player, &k, used)?;
        used.insert(rules::INVENTORY_OVER_ENCUMBERED);
        Ok(over_encumbered(w, f64::from(c)))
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

/// IT1's rule: over-encumbered when the carried weight is greater than the
/// carry weight; equal is not over.
pub fn over_encumbered(carried: f64, carry: f64) -> bool {
    carried > carry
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
    if !inv.readings.over_encumbered {
        return format!(
            "items (the model's answer, not the game's): carried weight {w}, carry weight {c}; what the game does when the first exceeds the second is not measured"
        );
    }
    let over = match inv.player_over(store, max, avs, &mut used) {
        Ok(true) => "over-encumbered".to_string(),
        Ok(false) => "not over-encumbered".to_string(),
        Err(why) => format!("over-encumbered open ({why})"),
    };
    format!(
        "items (the model's answer, not the game's): carried weight {w}, carry weight {c}; {over} (IT1: over when the first is greater than the second)"
    )
}
