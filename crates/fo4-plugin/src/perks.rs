//! What a perk record (PERK) stores, as far as the perk model of `fo4-vm`
//! needs (`spec/perks.md`): the perk's own conditions and `DATA` (trait,
//! level, ranks, playable, hidden), the next perk (`NNAM`), and its entries,
//! each a `PRKE` header (type, rank, priority) with its `DATA`, its
//! condition tabs (`PRKC` run-on with the `CTDA` run after it), and for an
//! entry point the `EPFT` data type, `EPFB`, `EPFD`, `EPF2` and `EPF3`, up
//! to the `PRKF` that closes it.
//!
//! Sources. fopdoc's Fallout New Vegas and Fallout 3 PERK pages
//! (https://tes5edit.github.io/fopdoc/FalloutNV/Records/PERK.html,
//! https://tes5edit.github.io/fopdoc/Fallout3/Records/PERK.html) give: the
//! perk `DATA` as five uint8 (trait, minimum level, ranks, playable,
//! hidden); `PRKE` as three uint8 (type, rank, priority); the types 0
//! quest and stage, 1 ability, 2 entry point; the effect `DATA` of each
//! type (a QUST FormID and a stage; a SPEL FormID; an entry point uint8, a
//! function uint8 and a condition tab count uint8); `PRKC` an int8 "run
//! on" followed by `CTDA`; `EPFT` a uint8 naming what `EPFD` holds (1 a
//! float32, 4 nothing); `EPF2` a button label; `EPF3` script flags, a
//! uint16; `PRKF` the end of an entry. fopdoc has no Fallout 4 PERK page.
//! The Fallout 4 differences are our own reading of the winning records of
//! one installation (`perk_census` of `fo4-vm`, `spec/perk-census.txt`),
//! kept only as far as its bands support it: the stage `DATA` of 6 bytes (a
//! QUST FormID, then a uint16 stage), `EPFT` codes 1, 4, 5 and 8 with
//! `EPFD` of 4, none, 4 and 8 bytes, the uint16 `EPFB` (not in the earlier
//! games' pages) and the 4-byte `EPF2`. Every other byte is kept as stored.
//! What the entry points, the function codes and the data types mean is
//! not read here: each use is a pending rule of `fo4-vm`.
use crate::{condition, FormKey, LoadOrder, Record};
use fo4_core::{Budget, Error, Result};

/// The perk's own `DATA`.
pub const PERK_DATA_SIZE: usize = 5;
/// `PRKE` in every entry.
pub const PRKE_SIZE: usize = 3;

/// The entry types of fopdoc's pages.
pub mod kind {
    pub const QUEST_STAGE: u8 = 0;
    pub const ABILITY: u8 = 1;
    pub const ENTRY_POINT: u8 = 2;
}

/// The `EPFT` codes the census finds, with the `EPFD` size each comes with.
/// 1 a float32 and 4 nothing are fopdoc's earlier games' codes and agree
/// with the census; 5 (4 bytes) and 8 (8 bytes) are not described for
/// Fallout 4 anywhere public: their words are kept and resolved as
/// FormIDs on request only.
pub mod data_type {
    pub const FLOAT: u8 = 1;
    pub const NONE: u8 = 4;
    pub const FORM: u8 = 5;
    pub const FORM_FLOAT: u8 = 8;
}

fn err(r: &Record, code: &'static str, i: usize, want: &str, found: impl ToString) -> Error {
    Error::new(
        code,
        &r.source.file,
        r.subrecords[i].offset,
        format!(
            "{}.{} {want}",
            String::from_utf8_lossy(&r.signature),
            String::from_utf8_lossy(&r.subrecords[i].signature)
        ),
        found.to_string(),
    )
}

fn u16_at(d: &[u8], k: usize) -> u16 {
    u16::from_le_bytes([d[k], d[k + 1]])
}
fn u32_at(d: &[u8], k: usize) -> u32 {
    u32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}
fn f32_at(d: &[u8], k: usize) -> f32 {
    f32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}

/// The perk's own `DATA`, five uint8 in fopdoc's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerkData {
    pub trait_: u8,
    pub level: u8,
    pub ranks: u8,
    pub playable: u8,
    pub hidden: u8,
}

/// What an entry's `DATA` holds, by its type.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Type 0: a quest and a stage (6 bytes in the census: the uint16 at 4).
    Stage { quest: Option<FormKey>, stage: u16 },
    /// Type 1: a SPEL (4 bytes).
    Ability(Option<FormKey>),
    /// Type 2: entry point, function, condition tab count.
    Point { point: u8, function: u8, tabs: u8 },
    /// A type or size the census does not have, kept as stored.
    Unread { kind: u8, data: Vec<u8> },
}

/// One condition tab of an entry point: the `PRKC` run-on and the index of
/// the first `CTDA` after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tab {
    pub run_on: i8,
    pub first: usize,
}

/// One entry, `PRKE` to `PRKF`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The `PRKE` subrecord's index.
    pub index: usize,
    pub kind: u8,
    pub rank: u8,
    pub priority: u8,
    pub body: Body,
    pub tabs: Vec<Tab>,
    pub data_type: Option<u8>,
    /// `EPFB` (a uint16, unread meaning).
    pub epfb: Option<u16>,
    /// `EPFD` as stored.
    pub epfd: Option<Vec<u8>>,
    /// `EPF2` (4 bytes: kept as a word).
    pub epf2: Option<u32>,
    /// `EPF3` script flags.
    pub epf3: Option<u16>,
}

impl Entry {
    /// `EPFD` as a float32 (data type 1).
    pub fn float(&self) -> Option<f32> {
        match (self.data_type, &self.epfd) {
            (Some(data_type::FLOAT), Some(d)) if d.len() == 4 => Some(f32_at(d, 0)),
            _ => None,
        }
    }
    /// `EPFD`'s first word as stored (types 5 and 8).
    pub fn word(&self) -> Option<u32> {
        match &self.epfd {
            Some(d) if d.len() >= 4 => Some(u32_at(d, 0)),
            _ => None,
        }
    }
    /// `EPFD`'s second word as a float32 (type 8, 8 bytes).
    pub fn second_float(&self) -> Option<f32> {
        match (self.data_type, &self.epfd) {
            (Some(data_type::FORM_FLOAT), Some(d)) if d.len() == 8 => Some(f32_at(d, 4)),
            _ => None,
        }
    }
    /// The entry point, function and tab count of a type 2 entry.
    pub fn point(&self) -> Option<(u8, u8, u8)> {
        match self.body {
            Body::Point {
                point,
                function,
                tabs,
            } => Some((point, function, tabs)),
            _ => None,
        }
    }
}

/// A perk record as far as the model needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Perk {
    pub data: PerkData,
    /// The perk's own conditions (the run before `DATA`), the index of their
    /// first `CTDA`.
    pub conditions: Option<usize>,
    /// `NNAM`: the next perk.
    pub next: Option<FormKey>,
    pub entries: Vec<Entry>,
    /// The perk carries a VMAD.
    pub scripted: bool,
}

impl Perk {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Self> {
        if r.signature != *b"PERK" {
            return Err(Error::new(
                "RecordTypeMismatch",
                &r.source.file,
                r.source.offset,
                "PERK",
                String::from_utf8_lossy(&r.signature),
            ));
        }
        let f = &r.source.file;
        let n = r.subrecords.len();
        let mut data = None;
        let mut conditions = None;
        let mut next = None;
        let mut entries = Vec::new();
        let mut i = 0;
        while i < n {
            let s = &r.subrecords[i];
            let d = r.data(s);
            match &s.signature {
                b"DATA" if entries.is_empty() => {
                    if data.is_some() {
                        return Err(err(
                            r,
                            "DuplicatePerkField",
                            i,
                            "one DATA before PRKE",
                            "two",
                        ));
                    }
                    if d.len() != PERK_DATA_SIZE {
                        return Err(err(r, "PerkFieldSize", i, "of 5 bytes", d.len()));
                    }
                    data = Some(PerkData {
                        trait_: d[0],
                        level: d[1],
                        ranks: d[2],
                        playable: d[3],
                        hidden: d[4],
                    });
                    let cond = |k: usize| {
                        matches!(&r.subrecords[k].signature, b"CTDA" | b"CIS1" | b"CIS2")
                    };
                    let mut k = i;
                    while k > 0 && cond(k - 1) {
                        k -= 1;
                    }
                    if k < i {
                        conditions = Some(k);
                    }
                }
                b"NNAM" if entries.is_empty() => {
                    if d.len() != 4 {
                        return Err(err(r, "PerkFieldSize", i, "of 4 bytes", d.len()));
                    }
                    next = order.remap(plugin, u32_at(d, 0), f, s.offset)?;
                }
                b"PRKE" => {
                    let (e, end) = entry(r, order, plugin, i)?;
                    entries.push(e);
                    i = end;
                }
                _ => {}
            }
            i += 1;
        }
        let data = data.ok_or_else(|| {
            Error::new("PerkFieldMissing", f, r.source.offset, "PERK.DATA", "none")
        })?;
        Ok(Perk {
            data,
            conditions,
            next,
            entries,
            scripted: r.subrecords.iter().any(|s| s.signature == *b"VMAD"),
        })
    }
}

/// One entry from its `PRKE` at `i`; returns it and the index of its
/// `PRKF`.
fn entry(r: &Record, order: &LoadOrder, plugin: usize, i: usize) -> Result<(Entry, usize)> {
    let f = &r.source.file;
    let h = r.data(&r.subrecords[i]);
    if h.len() != PRKE_SIZE {
        return Err(err(r, "PerkFieldSize", i, "of 3 bytes", h.len()));
    }
    let mut e = Entry {
        index: i,
        kind: h[0],
        rank: h[1],
        priority: h[2],
        body: Body::Unread {
            kind: h[0],
            data: Vec::new(),
        },
        tabs: Vec::new(),
        data_type: None,
        epfb: None,
        epfd: None,
        epf2: None,
        epf3: None,
    };
    let n = r.subrecords.len();
    let mut j = i + 1;
    let mut body = false;
    while j < n {
        let s = &r.subrecords[j];
        let d = r.data(s);
        let sized = |want: usize| -> Result<()> {
            if d.len() != want {
                return Err(err(
                    r,
                    "PerkFieldSize",
                    j,
                    &format!("of {want} bytes"),
                    d.len(),
                ));
            }
            Ok(())
        };
        match &s.signature {
            b"PRKF" => {
                if !body {
                    return Err(err(r, "PerkEntryOrder", j, "after an entry's DATA", "PRKF"));
                }
                return Ok((e, j));
            }
            b"DATA" if !body => {
                body = true;
                e.body = match (e.kind, d.len()) {
                    (kind::QUEST_STAGE, 6) => Body::Stage {
                        quest: order.remap(plugin, u32_at(d, 0), f, s.offset)?,
                        stage: u16_at(d, 4),
                    },
                    (kind::ABILITY, 4) => {
                        Body::Ability(order.remap(plugin, u32_at(d, 0), f, s.offset)?)
                    }
                    (kind::ENTRY_POINT, 3) => Body::Point {
                        point: d[0],
                        function: d[1],
                        tabs: d[2],
                    },
                    (k, _) => Body::Unread {
                        kind: k,
                        data: d.to_vec(),
                    },
                };
            }
            b"PRKC" => {
                sized(1)?;
                let first = j + 1;
                if r.subrecords.get(first).map(|x| x.signature) != Some(*b"CTDA") {
                    return Err(err(
                        r,
                        "PerkEntryOrder",
                        j,
                        "followed by CTDA",
                        "another tag",
                    ));
                }
                e.tabs.push(Tab {
                    run_on: d[0] as i8,
                    first,
                });
            }
            b"CTDA" | b"CIS1" | b"CIS2" => {}
            b"EPFT" => {
                sized(1)?;
                e.data_type = Some(d[0]);
            }
            b"EPFB" => {
                sized(2)?;
                e.epfb = Some(u16_at(d, 0));
            }
            b"EPFD" => e.epfd = Some(d.to_vec()),
            b"EPF2" => {
                sized(4)?;
                e.epf2 = Some(u32_at(d, 0));
            }
            b"EPF3" => {
                sized(2)?;
                e.epf3 = Some(u16_at(d, 0));
            }
            b"PRKE" => {
                return Err(err(
                    r,
                    "PerkEntryOrder",
                    j,
                    "a PRKF before the next PRKE",
                    "PRKE",
                ));
            }
            _ => {
                return Err(err(
                    r,
                    "PerkEntryOrder",
                    j,
                    "an entry's subrecord",
                    "another tag",
                ));
            }
        }
        j += 1;
    }
    Err(err(
        r,
        "PerkEntryOrder",
        i,
        "closed by PRKF",
        "the record's end",
    ))
}

/// The conditions of a run starting at subrecord `first` (the perk's own,
/// or a tab's), or none.
pub fn conditions_at(
    r: &Record,
    first: Option<usize>,
    b: &Budget,
) -> Result<Vec<condition::Condition>> {
    let Some(first) = first else {
        return Ok(Vec::new());
    };
    Ok(condition::lists(r, b)?
        .into_iter()
        .find(|l| l.first == first)
        .map(|l| l.conditions)
        .unwrap_or_default())
}

/// `EPFD`'s first word resolved through the record's plugin (types 5 and
/// 8: whether it is a FormID is checked by the caller against the store).
pub fn data_form(
    r: &Record,
    e: &Entry,
    order: &LoadOrder,
    plugin: usize,
) -> Result<Option<FormKey>> {
    let Some(w) = e.word() else {
        return Ok(None);
    };
    let off = r
        .subrecords
        .iter()
        .skip(e.index)
        .find(|s| s.signature == *b"EPFD")
        .map_or(r.source.offset, |s| s.offset);
    order.remap(plugin, w, &r.source.file, off)
}

/// The perks an actor base lists (`PRKR`: a perk FormID then a rank byte, 5
/// bytes each), with the rank byte, in stored order.
pub fn base_perks(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Vec<(FormKey, u8)>> {
    let mut out = Vec::new();
    for (i, s) in r.subrecords.iter().enumerate() {
        if s.signature != *b"PRKR" {
            continue;
        }
        let d = r.data(s);
        if d.len() != 5 {
            return Err(err(r, "PerkFieldSize", i, "of 5 bytes", d.len()));
        }
        if let Some(k) = order.remap(plugin, u32_at(d, 0), &r.source.file, s.offset)? {
            out.push((k, d[4]));
        }
    }
    Ok(out)
}
