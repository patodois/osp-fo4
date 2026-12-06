//! Aliases filled by a search over placed references (`spec/vm.md`, Alias
//! fills by search): a reference or collection alias that stores
//! conditions (`CTDA`) and no other fill value (no forced or unique
//! reference, location alias reference, story event, created, external or
//! linked fill) is read as the editor's "find matching reference": every
//! placed reference is a candidate, tried as the subject (run-on word 0)
//! of the alias's conditions.
//!
//! Every reading here is a pending rule behind `quest_run
//! --alias-match-conditions` (`quest_alias_match_conditions_v1`), off by
//! default; where several references match a reference alias without the
//! "Closest" bit, the game's choice is not in the data, and only
//! `--alias-match-order` (`quest_alias_match_placement_order_v1`, pending)
//! picks the first in placement order.
//!
//! The alias flag bits (`FNAM`) are read as UESP's alias `FNAM` table
//! gives them (`crate::quest::ALIAS_OPTIONAL` and the rest). AL1 measured
//! two of them in the running game: "In Loaded Area" and "Closest"
//! (`quest_alias_loaded_area_al1_v1`, `quest_alias_closest_al1_v1`,
//! `--alias-match-loaded`, `crate::quest::loaded_search`). "Allow
//! Disabled" is read only behind `--alias-match-allow-disabled`
//! ([`allow_disabled_left_out`], `quest_alias_allow_disabled_v1`, pending:
//! a model found after AL1). Not read: dead or reserved references,
//! references other aliases hold. Without that switch a candidate whose
//! own record flag 0x800 (initially disabled) is set and whose conditions
//! hold leaves the search open.
use crate::{bind, cond, cond::Facts, rules};
use fo4_core::Budget;
use fo4_plugin::{
    actor::Context,
    condition::{flag, Comparison, Condition},
    typed::Store,
    FormKey,
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
};

/// The record flag read as initially disabled (as the enable chain reads
/// it, `data::chain_state`).
pub const INITIALLY_DISABLED: u32 = 0x800;

/// Whether a base can never hold a keyword, by (base, keyword).
type NoSourceCache = HashMap<(FormKey, FormKey), Result<bool, &'static str>>;

/// The placed references of the load order, read once when a run turns the
/// search on.
#[derive(Debug, Default)]
pub struct MatchIndex {
    /// Winning, not deleted placed references, in placement order.
    pub refs: Vec<FormKey>,
    /// Whether each reference's own record flag 0x800 is set.
    pub disabled: Vec<bool>,
    /// Whether each reference stores an enable parent (`XESP`).
    pub parented: Vec<bool>,
    /// The references of each base (`NAME`), by index into `refs`.
    pub by_base: HashMap<FormKey, Vec<u32>>,
    /// The bases whose keywords (`keyword::of_base`) hold each keyword.
    pub bases_by_keyword: HashMap<FormKey, Vec<FormKey>>,
    /// Bases whose keywords the records do not settle (a template, an
    /// unread list): a candidate of every keyword search.
    pub open_keywords: Vec<FormKey>,
    /// The location ref types of each reference: its own `XLRT` and the
    /// special reference rows (`LCSR`) of every location that name it.
    pub types_of: HashMap<FormKey, Vec<FormKey>>,
    /// The references carrying each location ref type, by index.
    pub by_ref_type: HashMap<FormKey, Vec<u32>>,
    /// Every keyword whose FormID some object modification (`OMOD`)
    /// carries at any byte of any subrecord: the keywords a weapon's or
    /// armour's instance might take from a modification.
    pub mod_keywords: HashSet<FormKey>,
    /// [`keyword_in_no_source`] by (base, keyword), kept once read.
    pub no_source: RefCell<NoSourceCache>,
    /// The exterior cells by grid square, for where a candidate stands.
    pub grid: RefCell<crate::condstate::Grid>,
}

impl MatchIndex {
    pub fn read(store: &Store, b: &Budget) -> MatchIndex {
        // The placed references read in a row, each plugin checked stable
        // once before and once after (W2c); a plugin changed meanwhile
        // gives what reading each with its own checks gives.
        let mut reads = store.reads();
        let ix = Self::read_with(store, b, |k, bb| reads.raw_with_plugin(k, bb));
        if reads.end().is_ok() {
            return ix;
        }
        Self::read_with(store, b, |k, bb| store.raw_with_plugin(k, bb))
    }

    /// [`MatchIndex::read`] with each placed reference read by `raw`.
    fn read_with(
        store: &Store,
        b: &Budget,
        mut raw: impl FnMut(&FormKey, &Budget) -> fo4_core::Result<Option<(fo4_plugin::Record, usize)>>,
    ) -> MatchIndex {
        let mut ix = MatchIndex::default();
        let word = |r: &fo4_plugin::Record, plugin: usize, s: &fo4_plugin::Subrecord, w: u32| {
            store
                .order()
                .remap(plugin, w, &r.source.file, s.offset)
                .ok()
                .flatten()
        };
        let mut at: HashMap<FormKey, u32> = HashMap::new();
        for (o, _cell) in store.placement_cells() {
            if o.deleted || !cond::PLACED.contains(&&o.signature) {
                continue;
            }
            let k = store.overrides().form_key(o.key, store.order());
            if at.contains_key(&k) {
                continue;
            }
            let bb = b.child();
            let Ok(Some((r, plugin))) = raw(&k, &bb) else {
                continue;
            };
            let i = ix.refs.len() as u32;
            let mut types = Vec::new();
            let mut base = None;
            let mut parented = false;
            for s in &r.subrecords {
                let d = r.data(s);
                match &s.signature {
                    b"NAME" if d.len() == 4 => {
                        base = word(&r, plugin, s, u32::from_le_bytes([d[0], d[1], d[2], d[3]]));
                    }
                    b"XESP" => parented = true,
                    b"XLRT" => {
                        for c in d.as_chunks::<4>().0 {
                            if let Some(t) = word(&r, plugin, s, u32::from_le_bytes(*c)) {
                                types.push(t);
                            }
                        }
                    }
                    _ => {}
                }
            }
            ix.refs.push(k.clone());
            ix.disabled.push(r.flags & INITIALLY_DISABLED != 0);
            ix.parented.push(parented);
            at.insert(k.clone(), i);
            if let Some(base) = base {
                ix.by_base.entry(base).or_default().push(i);
            }
            if !types.is_empty() {
                ix.types_of.insert(k, types);
            }
        }
        // The special reference rows of every location.
        let locations: Vec<FormKey> = store
            .winners()
            .filter(|w| !w.deleted && w.signature == *b"LCTN")
            .map(|w| store.overrides().form_key(w.key, store.order()))
            .collect();
        for l in locations {
            let Ok(Some(rows)) = crate::quest::special_references(store, &l, &b.child()) else {
                continue;
            };
            for (t, r) in rows {
                if let (Some(t), Some(r)) = (t, r) {
                    let v = ix.types_of.entry(r).or_default();
                    if !v.contains(&t) {
                        v.push(t);
                    }
                }
            }
        }
        for (k, types) in &ix.types_of {
            if let Some(i) = at.get(k) {
                for t in types {
                    ix.by_ref_type.entry(t.clone()).or_default().push(*i);
                }
            }
        }
        for v in ix.by_ref_type.values_mut() {
            v.sort_unstable();
            v.dedup();
        }
        // The keywords of every base a placed reference names.
        let mut bases: Vec<&FormKey> = ix.by_base.keys().collect();
        bases.sort();
        let mut by_kw: HashMap<FormKey, Vec<FormKey>> = HashMap::new();
        let mut open = Vec::new();
        for base in bases {
            match crate::keyword::of_base(store, base, &b.child()) {
                crate::keyword::Base::Read(set, whole) => {
                    for kw in set {
                        by_kw.entry(kw).or_default().push(base.clone());
                    }
                    if !whole {
                        open.push(base.clone());
                    }
                }
                crate::keyword::Base::Open(_) => open.push(base.clone()),
            }
        }
        ix.bases_by_keyword = by_kw;
        ix.open_keywords = open;
        // Every word of every OMOD that names a keyword, at any offset.
        let mods: Vec<FormKey> = store
            .winners()
            .filter(|w| !w.deleted && w.signature == *b"OMOD")
            .map(|w| store.overrides().form_key(w.key, store.order()))
            .collect();
        for m in mods {
            let bb = b.child();
            let Ok(Some((r, plugin))) = store.raw_with_plugin(&m, &bb) else {
                continue;
            };
            for s in &r.subrecords {
                let d = r.data(s);
                for o in 0..d.len().saturating_sub(3) {
                    let w = u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
                    if let Ok(Some(k)) = store.order().remap(plugin, w, &r.source.file, s.offset) {
                        if store.signature(&k) == Some(*b"KYWD") {
                            ix.mod_keywords.insert(k);
                        }
                    }
                }
            }
        }
        ix
    }

    /// The cell a candidate stands in where its record places it
    /// (`world_placed_position_v1`).
    pub fn stored_cell(
        &self,
        store: &Store,
        max: u64,
        k: &FormKey,
    ) -> Result<FormKey, &'static str> {
        crate::condstate::stored_cell(store, max, k, &mut self.grid.borrow_mut())
    }

    /// [`keyword_in_no_source`], kept once read.
    pub fn no_source(
        &self,
        store: &Store,
        max: u64,
        base: &FormKey,
        keyword: &FormKey,
    ) -> Result<bool, &'static str> {
        let key = (base.clone(), keyword.clone());
        if let Some(r) = self.no_source.borrow().get(&key) {
            return *r;
        }
        let r = keyword_in_no_source(store, max, base, keyword, Some(&self.mod_keywords));
        self.no_source.borrow_mut().insert(key, r);
        r
    }

    /// Whether a reference carries a location ref type (function 561 on a
    /// candidate, `cond_fn_561_ref_type_v1`).
    pub fn has_ref_type(&self, r: &FormKey, t: &FormKey) -> bool {
        self.types_of.get(r).is_some_and(|v| v.contains(t))
    }

    /// The candidates a condition that must hold narrows the search to, by
    /// index in placement order; `None` when it does not narrow.
    fn narrow(
        &self,
        c: &fo4_plugin::condition::Ctda,
        ctx: Context<'_>,
        file: &str,
    ) -> Option<Vec<u32>> {
        if c.run_on != 0 || c.flags() & (flag::SWAP | flag::ALIASES | flag::PACK_DATA) != 0 {
            return None;
        }
        let holds_when_true = match (c.operator(), c.comparison()) {
            (0 | 3, Comparison::Float(v)) => v == 1.0,
            (1 | 2, Comparison::Float(v)) => v == 0.0,
            _ => false,
        };
        if !holds_when_true {
            return None;
        }
        let p = fo4_plugin::condition::form(ctx, c.param1, file, 0).ok()??;
        let refs_of = |bases: &mut dyn Iterator<Item = &FormKey>| -> Vec<u32> {
            let mut v: Vec<u32> = bases
                .filter_map(|b| self.by_base.get(b))
                .flatten()
                .copied()
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        match c.function {
            72 => Some(self.by_base.get(&p).cloned().unwrap_or_default()),
            560 => {
                let listed = self
                    .bases_by_keyword
                    .get(&p)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                Some(refs_of(&mut listed.iter().chain(self.open_keywords.iter())))
            }
            561 => Some(self.by_ref_type.get(&p).cloned().unwrap_or_default()),
            _ => None,
        }
    }
}

/// The conditions of a list that must hold for it to hold: those in an OR
/// group of one (`cond_list_or_groups_v1`).
fn required(list: &[Condition]) -> Vec<&Condition> {
    let mut out = Vec::new();
    for (i, c) in list.iter().enumerate() {
        let prev_or = i > 0 && list[i - 1].ctda.or();
        if !prev_or && !c.ctda.or() {
            out.push(c);
        }
    }
    out
}

/// What a search found: the references whose conditions hold, in placement
/// order.
pub type Found = Result<Vec<FormKey>, &'static str>;

/// Every candidate's outcome of one search.
#[derive(Debug, Default, Clone)]
pub struct Tried {
    /// How many candidates were tried.
    pub tried: usize,
    /// The candidates whose conditions hold and that are not initially
    /// disabled, in placement order.
    pub found: Vec<FormKey>,
    /// Initially disabled candidates whose conditions hold.
    pub disabled: Vec<FormKey>,
    /// Candidates whose conditions are open, with the first reason.
    pub open: Vec<(FormKey, &'static str)>,
}
impl Tried {
    /// The search's answer: open when a candidate's conditions are, or when
    /// an initially disabled reference matches.
    pub fn found(&self) -> Found {
        if let Some((_, why)) = self.open.first() {
            return Err(why);
        }
        if !self.disabled.is_empty() {
            return Err("an initially disabled reference matches: whether the alias allows disabled references is in a flag bit not established");
        }
        Ok(self.found.clone())
    }
}

/// Whether the allow-disabled reading (`quest_alias_allow_disabled_v1`,
/// pending) leaves candidate `i` out of a search: the alias's `FNAM`
/// `flags` lack "Allow Disabled" (0x80), the reference's own flag 0x800 is
/// set, it stores no enable parent and its key is not in `enabled` (the
/// references the run enabled).
pub fn allow_disabled_left_out(
    ix: &MatchIndex,
    i: u32,
    flags: u32,
    enabled: &BTreeSet<String>,
) -> bool {
    let i = i as usize;
    flags & ALLOW_DISABLED == 0
        && ix.disabled[i]
        && !ix.parented[i]
        && !enabled.contains(&bind::record_key(&ix.refs[i]))
}

/// Alias `FNAM` bit "Allow Disabled" (UESP's alias `FNAM` table).
pub const ALLOW_DISABLED: u32 = 0x80;

/// A search's answer under the allow-disabled reading
/// (`quest_alias_allow_disabled_v1`): with the alias's "Allow Disabled" bit
/// an initially disabled match fills as any other, in placement order
/// (`at` gives a reference's index); without it, as [`Tried::found`].
pub fn found_allow_disabled(mut t: Tried, flags: u32, at: impl Fn(&FormKey) -> usize) -> Found {
    if flags & ALLOW_DISABLED != 0 && !t.disabled.is_empty() {
        let mut all: Vec<(usize, FormKey)> = t
            .found
            .drain(..)
            .chain(t.disabled.drain(..))
            .map(|k| (at(&k), k))
            .collect();
        all.sort();
        t.found = all.into_iter().map(|(_, k)| k).collect();
    }
    t.found()
}

/// The candidates of a search: the placed references the list's narrowest
/// required condition (a base, a keyword or a ref type) leaves, by index in
/// placement order, with that condition's function. `Err` when no
/// condition narrows the search.
pub fn candidates(
    ix: &MatchIndex,
    list: &[Condition],
    ctx: Context<'_>,
    file: &str,
) -> Result<(Vec<u32>, u16), &'static str> {
    let mut cands: Option<(Vec<u32>, u16)> = None;
    for c in required(list) {
        if let Some(v) = ix.narrow(&c.ctda, ctx, file) {
            if cands.as_ref().is_none_or(|x| v.len() < x.0.len()) {
                cands = Some((v, c.ctda.function));
            }
        }
    }
    cands.ok_or("no condition that must hold narrows the search (a base, a keyword or a ref type)")
}

/// Tries the given candidates (indexes into [`MatchIndex::refs`]) as the
/// subject of the list (`quest_alias_match_conditions_v1`); `facts` gets
/// each candidate through [`Facts::set_fill_candidate`]. `Err`: these
/// facts cannot try a candidate.
pub fn try_candidates(
    ix: &MatchIndex,
    list: &[Condition],
    cands: &[u32],
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<Tried, &'static str> {
    used.insert(rules::ALIAS_MATCH_CONDITIONS);
    let mut out = Tried::default();
    for &i in cands {
        let k = ix.refs[i as usize].clone();
        if !facts.set_fill_candidate(Some(k.clone())) {
            return Err("these facts cannot try a candidate");
        }
        out.tried += 1;
        let t = cond::eval_list_with(list, ctx, file, facts, cond::Combine::OrGroups, used);
        match t {
            cond::Truth::True if ix.disabled[i as usize] => out.disabled.push(k),
            cond::Truth::True => out.found.push(k),
            cond::Truth::False => {}
            cond::Truth::Undetermined(why) => {
                let w = why
                    .first()
                    .map_or("a candidate's conditions are open", |w| w.why);
                out.open.push((k, w));
            }
        }
    }
    facts.set_fill_candidate(None);
    Ok(out)
}

/// Tries every candidate the list's narrowest required condition (a base,
/// a keyword or a ref type) leaves as the subject of the list
/// (`quest_alias_match_conditions_v1`); `facts` gets each candidate through
/// [`Facts::set_fill_candidate`]. `Err`: no condition narrows the search,
/// or these facts cannot try a candidate.
pub fn try_all(
    ix: &MatchIndex,
    list: &[Condition],
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<Tried, &'static str> {
    used.insert(rules::ALIAS_MATCH_CONDITIONS);
    let (cands, _) = candidates(ix, list, ctx, file)?;
    try_candidates(ix, list, &cands, ctx, file, facts, used)
}

/// [`try_all`]'s answer ([`Tried::found`]).
pub fn search(
    ix: &MatchIndex,
    list: &[Condition],
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Found {
    try_all(ix, list, ctx, file, facts, used)?.found()
}

/// The longest chain of templates and leveled actor lists followed.
pub const MAX_TEMPLATE_DEPTH: usize = 8;

/// Function 560 on a search's candidate whose base the records leave open
/// (`quest_alias_match_conditions_v1`): `Ok(false)` when the keyword is
/// in none of the sources a templated actor base can take keywords from
/// (its own `KWDA` and its race's, and those of every base its template
/// (`TPLT`) reaches, through the entries (`LVLO`) of leveled actor lists),
/// or, for a weapon or armour, in neither its `KWDA` nor any object
/// modification (`mods`, [`MatchIndex::mod_keywords`]). `Err` when one of
/// them holds it, or a source does not read.
pub fn keyword_in_no_source(
    store: &Store,
    max: u64,
    base: &FormKey,
    keyword: &FormKey,
    mods: Option<&HashSet<FormKey>>,
) -> Result<bool, &'static str> {
    const SOME: &str =
        "a source the template can give holds the keyword: which one applies is not established";
    let mut seen: BTreeSet<FormKey> = BTreeSet::new();
    let mut todo = vec![(base.clone(), 0usize)];
    while let Some((k, depth)) = todo.pop() {
        if !seen.insert(k.clone()) {
            continue;
        }
        if depth > MAX_TEMPLATE_DEPTH {
            return Err("a chain of templates longer than the search follows");
        }
        let b = Budget::new(max);
        let Ok(Some((r, plugin))) = store.raw_with_plugin(&k, &b) else {
            return Err("a template names no winning record");
        };
        let word = |s: &fo4_plugin::Subrecord| -> Option<FormKey> {
            let d = <[u8; 4]>::try_from(r.data(s)).ok()?;
            store
                .order()
                .remap(plugin, u32::from_le_bytes(d), &r.source.file, s.offset)
                .ok()?
        };
        match &r.signature {
            b"NPC_" => {
                let own = crate::keyword::kwda(store, &r, plugin).ok_or("a KWDA does not read")?;
                if own.contains(keyword) {
                    return Err(SOME);
                }
                if let Some(race) = r
                    .subrecords
                    .iter()
                    .find(|s| s.signature == *b"RNAM")
                    .and_then(word)
                {
                    let Ok(Some((rr, rp))) = store.raw_with_plugin(&race, &b) else {
                        return Err("a race names no winning record");
                    };
                    if crate::keyword::kwda(store, &rr, rp)
                        .ok_or("a race's KWDA does not read")?
                        .contains(keyword)
                    {
                        return Err(SOME);
                    }
                }
                if let Some(t) = r
                    .subrecords
                    .iter()
                    .find(|s| s.signature == *b"TPLT")
                    .and_then(word)
                {
                    todo.push((t, depth + 1));
                }
            }
            b"LVLN" => {
                let ctx = Context {
                    order: store.order(),
                    plugin,
                };
                let l = fo4_plugin::actor::Leveled::decode(&r, ctx, &b)
                    .map_err(|_| "a leveled actor list does not read")?;
                for e in l.entries {
                    let t = e.reference.key.ok_or("a leveled entry names no record")?;
                    todo.push((t, depth + 1));
                }
            }
            b"WEAP" | b"ARMO" if depth == 0 => {
                let own = crate::keyword::kwda(store, &r, plugin).ok_or("a KWDA does not read")?;
                let mods = mods.ok_or("object modifications are not read here")?;
                if own.contains(keyword) || mods.contains(keyword) {
                    return Err("an object modification can carry the keyword");
                }
            }
            _ => return Err("a template that is not an actor base or a leveled actor list"),
        }
    }
    Ok(false)
}

/// The keywords of a location record (`KWDA`).
fn location_keywords(
    store: &Store,
    max: u64,
    l: &FormKey,
) -> Result<BTreeSet<FormKey>, &'static str> {
    let b = Budget::new(max);
    let Some((r, plugin)) = store
        .raw_with_plugin(l, &b)
        .map_err(|_| "the location record could not be read")?
    else {
        return Err("the location names no winning record");
    };
    crate::keyword::kwda(store, &r, plugin).ok_or("the location's keywords do not read")
}

/// The location a candidate standing in a cell is in (function 562): the
/// cell's `XLCN`; for an exterior cell naming none, its worldspace's
/// `XLCN`; `None` when neither names one.
pub fn candidate_location(
    store: &Store,
    max: u64,
    cell: &FormKey,
) -> Result<Option<FormKey>, &'static str> {
    if let Ok(l) = crate::condstate::cell_location(store, max, cell) {
        return Ok(Some(l));
    }
    let Some(world) = store.world(cell) else {
        return Ok(None);
    };
    let b = Budget::new(max);
    let Some((r, plugin)) = store
        .raw_with_plugin(&world, &b)
        .map_err(|_| "the worldspace record could not be read")?
    else {
        return Err("the worldspace names no winning record");
    };
    let Some(s) = r.subrecords.iter().find(|s| s.signature == *b"XLCN") else {
        return Ok(None);
    };
    let d = <[u8; 4]>::try_from(r.data(s)).map_err(|_| "a worldspace XLCN of another size")?;
    store
        .order()
        .remap(plugin, u32::from_le_bytes(d), &r.source.file, s.offset)
        .map_err(|_| "the worldspace's XLCN names no plugin")
}

/// Function 562 on a candidate (`cond_fn_562_location_keyword_v1`): the
/// location of the cell it stands in holds the keyword (1); neither that
/// location nor any parent holds it (0); only a parent does: open.
pub fn location_has_keyword(
    store: &Store,
    max: u64,
    location: &FormKey,
    keyword: &FormKey,
) -> Result<bool, &'static str> {
    if location_keywords(store, max, location)?.contains(keyword) {
        return Ok(true);
    }
    let mut at = location.clone();
    for _ in 0..crate::chain::MAX_PARENT_LINKS {
        match crate::chain::parent_location(store, max, &at)? {
            None => return Ok(false),
            Some(p) => {
                if location_keywords(store, max, &p)?.contains(keyword) {
                    return Err("a parent location holds the keyword: whether a parent's keywords count is not established");
                }
                at = p;
            }
        }
    }
    Err("the chain of parents is longer than the run follows")
}

/// The label of a reference for the census (its record key).
pub fn label(k: &FormKey) -> String {
    bind::record_key(k)
}
