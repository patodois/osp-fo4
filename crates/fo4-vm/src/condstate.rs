//! What the conditions step reads from the records for condition functions
//! and natives that ask about an actor or a reference (`spec/conditions.md`,
//! The state step): an actor base's faction list with its rank bytes
//! (`SNAM`), its perk list (`PRKR`), its ACBS bit 0, its keywords and its
//! race's (`keyword::of_base`), and where a placed reference stands as
//! stored (its interior cell, or the exterior cell of its worldspace whose
//! grid square holds its stored position) with that cell's location
//! (`XLCN`). Every reading is our own over the winning records; what the
//! game answers from them is behaviour, each use a pending rule
//! (`rules::COND_FN_*_STATE`, `rules::NATIVE_FACTION_RANK`,
//! `rules::NATIVE_BASE_SEX`). A base naming a template (`TPLT`) is left
//! open: which template gives which trait is not established.
use crate::{bind, cond::Party, data::key_record};
use fo4_core::Budget;
use fo4_plugin::{typed::Store, FormKey};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Why an answer is left open: the actor's base is not read here.
pub const NO_PLAYER_BASE: &str = "the player's base is not named";

/// An actor base record that names no template, with the plugin its
/// FormIDs resolve through.
fn untemplated(
    store: &Store,
    max: u64,
    base: &FormKey,
) -> Result<(fo4_plugin::Record, usize), &'static str> {
    let (r, plugin) = store
        .raw_with_plugin(base, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the base names no winning record")?;
    if r.signature != *b"NPC_" {
        return Err("the base is not an actor base (NPC_)");
    }
    if r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
        return Err(TEMPLATED);
    }
    Ok((r, plugin))
}

/// Every faction an untemplated actor base lists (`SNAM`: a faction FormID,
/// then a rank byte read as signed), by the faction's record key, with the
/// rank as stored (negative ranks included).
pub fn faction_ranks(
    store: &Store,
    max: u64,
    base: &FormKey,
) -> Result<BTreeMap<String, i32>, &'static str> {
    let (r, plugin) = untemplated(store, max, base)?;
    let mut out = BTreeMap::new();
    for s in r.subrecords.iter().filter(|s| s.signature == *b"SNAM") {
        let d = r.data(s);
        if d.len() != 5 {
            return Err("a faction entry (SNAM) of another size");
        }
        let id = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        if let Some(k) = store
            .order()
            .remap(plugin, id, &r.source.file, s.offset)
            .ok()
            .flatten()
        {
            out.insert(bind::record_key(&k), i32::from(d[4] as i8));
        }
    }
    Ok(out)
}

/// The perks an untemplated actor base lists (`PRKR`: a perk FormID, then a
/// rank byte), by record key.
pub fn perks(store: &Store, max: u64, base: &FormKey) -> Result<BTreeSet<String>, &'static str> {
    let (r, plugin) = untemplated(store, max, base)?;
    let mut out = BTreeSet::new();
    for s in r.subrecords.iter().filter(|s| s.signature == *b"PRKR") {
        let d = r.data(s);
        if d.len() != 5 {
            return Err("a perk entry (PRKR) of another size");
        }
        let id = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        if let Some(k) = store
            .order()
            .remap(plugin, id, &r.source.file, s.offset)
            .ok()
            .flatten()
        {
            out.insert(bind::record_key(&k));
        }
    }
    Ok(out)
}

/// ACBS bit 0 of an untemplated actor base (`spec/actor.md`: it selects the
/// race's second section, its second voice type and the second skeleton),
/// as 0 or 1.
pub fn sex(store: &Store, max: u64, base: &FormKey) -> Result<u32, &'static str> {
    let (r, _) = untemplated(store, max, base)?;
    let mut it = r.subrecords.iter().filter(|s| s.signature == *b"ACBS");
    let s = it.next().ok_or("the actor base has no ACBS")?;
    if it.next().is_some() {
        return Err("the actor base has two ACBS");
    }
    let d = r.data(s);
    if d.len() < 4 {
        return Err("an ACBS shorter than its flag word");
    }
    Ok(u32::from_le_bytes([d[0], d[1], d[2], d[3]]) & 1)
}

/// Why a trait of a templated actor base is open.
pub const TEMPLATED: &str =
    "a templated actor base: which template gives the trait is not established";
/// Why a keyword absent from a base's records read is open.
pub const NOT_WHOLE: &str = "absent from the records read, which do not cover every source";

/// Whether a base's keywords, with its race's for an actor base, hold the
/// keyword (`keyword::of_base`): `Err` where the records read do not cover
/// every source of a keyword the base lacks.
pub fn base_has_keyword(
    store: &Store,
    max: u64,
    base: &FormKey,
    keyword: &FormKey,
) -> Result<bool, &'static str> {
    keyword_in(&base_keywords(store, max, base), keyword)
}

/// A base's keywords as [`base_has_keyword`] reads them: the set and
/// whether it covers every source, or why nothing settles it.
pub type BaseKeywords = Result<(BTreeSet<FormKey>, bool), &'static str>;

/// [`crate::keyword::of_base`] of `base`, for [`keyword_in`].
pub fn base_keywords(store: &Store, max: u64, base: &FormKey) -> BaseKeywords {
    match crate::keyword::of_base(store, base, &Budget::new(max)) {
        crate::keyword::Base::Read(set, whole) => Ok((set, whole)),
        crate::keyword::Base::Open(why) => Err(why),
    }
}

/// Whether `keyword` is among a base's keywords ([`base_keywords`]): absent
/// from a set that does not cover every source is [`NOT_WHOLE`].
pub fn keyword_in(read: &BaseKeywords, keyword: &FormKey) -> Result<bool, &'static str> {
    let (set, whole) = read.as_ref().map_err(|why| *why)?;
    let has = set.contains(keyword);
    if !has && !whole {
        return Err(NOT_WHOLE);
    }
    Ok(has)
}

/// The base of a party: a placed reference's `NAME`, or the player's base
/// the caller names.
pub fn base_of_party(
    store: &Store,
    max: u64,
    who: &Party,
    player_base: Option<&FormKey>,
) -> Result<FormKey, &'static str> {
    match who {
        Party::Player => player_base.cloned().ok_or(NO_PLAYER_BASE),
        Party::Record(k) => bind::base_of(store, k, &Budget::new(max))
            .ok()
            .flatten()
            .ok_or("the reference names no base"),
    }
}

/// A location record's location as a cell stores it (`XLCN`).
pub fn cell_location(store: &Store, max: u64, cell: &FormKey) -> Result<FormKey, &'static str> {
    store
        .get::<fo4_plugin::typed::Cell>(cell, &Budget::new(max))
        .ok()
        .flatten()
        .and_then(|x| x.data.location.and_then(|l| l.key))
        .ok_or("the cell names no location")
}

/// The exterior cells of the load order by (worldspace, grid square), read
/// once when first asked.
#[derive(Debug, Default)]
pub struct Grid(Option<GridCells>);

/// The exterior cell of each (worldspace, grid square), or why none is
/// one.
type GridCells = HashMap<(FormKey, i64, i64), Result<FormKey, &'static str>>;
impl Grid {
    /// The exterior cell of a worldspace whose grid square holds a position
    /// (as `track::exterior_cell` finds it).
    pub fn cell(
        &mut self,
        store: &Store,
        max: u64,
        world: &FormKey,
        pos: [f64; 3],
    ) -> Result<FormKey, &'static str> {
        let m = self.0.get_or_insert_with(|| {
            let mut m = GridCells::new();
            for c in store.cells() {
                let Some(world) = store.world(&c) else {
                    continue;
                };
                let b = Budget::new(max);
                let Some(x) = store.get::<fo4_plugin::typed::Cell>(&c, &b).ok().flatten() else {
                    continue;
                };
                if let Some(g) = x.data.grid {
                    let key = (world, i64::from(g.i), i64::from(g.j));
                    match m.get(&key) {
                        Some(_) => {
                            m.insert(key, Err("two cells of the worldspace at one grid square"));
                        }
                        None => {
                            m.insert(key, Ok(c));
                        }
                    }
                }
            }
            m
        });
        let g = [
            (pos[0] / crate::track::CELL_SIZE).floor() as i64,
            (pos[1] / crate::track::CELL_SIZE).floor() as i64,
        ];
        m.get(&(world.clone(), g[0], g[1]))
            .cloned()
            .unwrap_or(Err("no cell of the worldspace at that grid square"))
    }
}

/// The cell a placed reference stands in as stored: its interior cell, or
/// the exterior cell of its worldspace at its stored position
/// (`world_placed_position_v1`).
pub fn stored_cell(
    store: &Store,
    max: u64,
    k: &FormKey,
    grid: &mut Grid,
) -> Result<FormKey, &'static str> {
    let (space, pos) = crate::track::stored_position(store, max, k)?;
    if store.signature(&space) == Some(*b"WRLD") {
        grid.cell(store, max, &space, pos)
    } else {
        Ok(space)
    }
}

/// Whether a location is `want` (1), not `want` and not below it (0), or
/// below it in the chain of parents (`PNAM`), where whether a parent
/// location counts is not established (`Err`).
pub fn location_is(
    store: &Store,
    max: u64,
    at: &FormKey,
    want: &FormKey,
) -> Result<bool, &'static str> {
    if at == want {
        return Ok(true);
    }
    if crate::chain::is_child(store, max, want, at)? {
        return Err("the location is below the one named: whether a parent location counts is not established");
    }
    Ok(false)
}

/// Why a location above the grandparent is open under
/// `cond_fn_359_parent_grandparent_c1_v1`.
pub const ABOVE_GRANDPARENT: &str =
    "the location named is above the current location's grandparent: C1 measured the parent and the grandparent only";

/// How many parent links (`PNAM`) lead from `at` up to `want`: `Some(0)`
/// when they are one location, `None` when `want` is not in `at`'s chain of
/// parents.
pub fn location_steps(
    store: &Store,
    max: u64,
    at: &FormKey,
    want: &FormKey,
) -> Result<Option<usize>, &'static str> {
    if at == want {
        return Ok(Some(0));
    }
    let mut here = at.clone();
    for n in 1..=crate::chain::MAX_PARENT_LINKS {
        match crate::chain::parent_location(store, max, &here)? {
            None => return Ok(None),
            Some(p) if &p == want => return Ok(Some(n)),
            Some(p) => here = p,
        }
    }
    Err("the chain of parents is longer than the run follows")
}

/// The record key a party's handle stands for, `player` for the player.
pub fn party_key(p: &Party) -> String {
    match p {
        Party::Player => "player".into(),
        Party::Record(k) => bind::record_key(k),
    }
}

/// A record key as the record it names, when it is one.
pub fn key_form(k: &str) -> Option<FormKey> {
    key_record(k)
}
