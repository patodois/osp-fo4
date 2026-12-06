//! What the records store about effects, as far as the effect model of
//! `fo4-vm` needs (`spec/effects.md`): a magic effect's flags, resistance
//! actor value, archetype and actor value (MGEF `DATA`), the effect lists of
//! spells, enchantments and ingestibles (`EFID`, `EFIT` and the conditions
//! that follow each `EFIT`), and an ingestible's value, flags, addiction
//! spell and addiction chance (ALCH `ENIT`).
//!
//! Sources. fopdoc's Fallout New Vegas pages give the order of the fields
//! read here: MGEF `DATA` (flags a uint32 first, the resistance type the
//! fifth word, the archetype at byte 64 and the actor value at byte 68 by
//! the sizes of the fields before them), the effect collection (`EFID` a
//! MGEF FormID, `EFIT` magnitude, area, duration, then a type and an actor
//! value, conditions after), and ALCH `ENIT` (value int32, flags, a
//! withdrawal or addiction SPEL FormID, the addiction chance float32, a
//! consume sound). The Fallout 4 sizes differ (MGEF `DATA` 152 bytes,
//! `EFIT` 12, ALCH `ENIT` 20) and fopdoc has no Fallout 4 page for these
//! records: that the same fields sit at the same places, the magnitude a
//! float32, the actor values FormIDs and the flags a uint32, is our own
//! reading of the winning records of one installation (`magic_effect_census` of
//! `fo4-vm`, `spec/magic-effect-census.txt`), kept only as far as its bands
//! support it; every other byte is kept as stored. What the game does with
//! these numbers is behaviour, and each use is a pending rule of `fo4-vm`.
use crate::{condition, FormKey, LoadOrder, Record};
use fo4_core::{Budget, Error, Result};

/// MGEF `DATA` in every winning magic effect of the census.
pub const MGEF_DATA_SIZE: usize = 152;
/// `EFIT` in every effect entry of the census.
pub const EFIT_SIZE: usize = 12;
/// ALCH `ENIT` in every winning ingestible of the census.
pub const ALCH_ENIT_SIZE: usize = 20;

/// Where MGEF `DATA` holds the resistance actor value, the archetype and
/// the actor value (fopdoc FNV order; our census places them in Fallout 4).
pub const MGEF_RESIST_AT: usize = 16;
pub const MGEF_ARCHETYPE_AT: usize = 64;
pub const MGEF_ACTOR_VALUE_AT: usize = 68;

/// MGEF flag bits named by fopdoc's Fallout New Vegas page. That Fallout 4
/// keeps their meaning is not established: the model reads them only under
/// its pending rules.
pub mod flag {
    pub const HOSTILE: u32 = 0x1;
    pub const RECOVER: u32 = 0x2;
    pub const DETRIMENTAL: u32 = 0x4;
    pub const NO_DURATION: u32 = 0x80;
    pub const NO_MAGNITUDE: u32 = 0x100;
}

/// The archetype fopdoc's Fallout New Vegas page names "Value Modifier".
/// That the code means the same in Fallout 4 is our reading only (it is the
/// archetype of most magic effects that name an actor value in the census).
pub const VALUE_MODIFIER: u32 = 0;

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

fn type_error(r: &Record, want: &str) -> Error {
    Error::new(
        "RecordTypeMismatch",
        &r.source.file,
        r.source.offset,
        want,
        String::from_utf8_lossy(&r.signature),
    )
}

fn single(r: &Record, tag: &[u8; 4]) -> Result<Option<usize>> {
    let mut found = None;
    for (i, s) in r.subrecords.iter().enumerate() {
        if s.signature == *tag {
            if found.is_some() {
                return Err(err(r, "DuplicateEffectField", i, "at most one", "two"));
            }
            found = Some(i);
        }
    }
    Ok(found)
}

fn sized(r: &Record, i: usize, n: usize) -> Result<&[u8]> {
    let d = r.data(&r.subrecords[i]);
    if d.len() != n {
        return Err(err(
            r,
            "EffectFieldSize",
            i,
            &format!("of {n} bytes"),
            d.len(),
        ));
    }
    Ok(d)
}

fn u32_at(d: &[u8], k: usize) -> u32 {
    u32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}

fn f32_at(d: &[u8], k: usize) -> f32 {
    f32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}

/// A magic effect (MGEF) as far as the effect model needs.
#[derive(Debug, Clone, PartialEq)]
pub struct MagicEffect {
    /// `DATA` word 0: the flags as stored.
    pub flags: u32,
    /// `DATA` byte 16: the resistance actor value (an AVIF where not zero).
    pub resist: Option<FormKey>,
    /// `DATA` byte 64: the archetype code as stored.
    pub archetype: u32,
    /// `DATA` byte 68 as stored, and as a FormID through the record's plugin.
    pub actor_value_raw: u32,
    pub actor_value: Option<FormKey>,
    /// The magic effect's own conditions (the run after `DNAM`), the
    /// subrecord index of their first `CTDA`.
    pub conditions: Option<usize>,
    /// The magic effect carries a VMAD (scripts attached).
    pub scripted: bool,
    /// `DATA` as stored.
    pub data: Vec<u8>,
}

impl MagicEffect {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize, b: &Budget) -> Result<Self> {
        if r.signature != *b"MGEF" {
            return Err(type_error(r, "MGEF"));
        }
        let i = single(r, b"DATA")?.ok_or_else(|| {
            Error::new(
                "EffectFieldMissing",
                &r.source.file,
                r.source.offset,
                "MGEF.DATA",
                "none",
            )
        })?;
        let d = sized(r, i, MGEF_DATA_SIZE)?;
        let o = r.subrecords[i].offset;
        let f = &r.source.file;
        let raw = u32_at(d, MGEF_ACTOR_VALUE_AT);
        let mut data = Vec::new();
        b.reserve(&mut data, d.len(), f, o)?;
        data.extend_from_slice(d);
        let conditions = r
            .subrecords
            .windows(2)
            .position(|w| w[0].signature == *b"DNAM" && w[1].signature == *b"CTDA")
            .map(|p| p + 1);
        Ok(MagicEffect {
            flags: u32_at(d, 0),
            resist: order.remap(plugin, u32_at(d, MGEF_RESIST_AT), f, o)?,
            archetype: u32_at(d, MGEF_ARCHETYPE_AT),
            actor_value_raw: raw,
            actor_value: order.remap(plugin, raw, f, o)?,
            conditions,
            scripted: r.subrecords.iter().any(|s| s.signature == *b"VMAD"),
            data,
        })
    }
    pub fn has(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }
}

/// One entry of an effect list: `EFID` then `EFIT` (12 bytes: a float32
/// magnitude, a uint32 area, a uint32 duration), and the conditions that
/// follow the `EFIT`.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectEntry {
    /// The `EFID` subrecord's index.
    pub index: usize,
    /// The magic effect (a MGEF in every entry of the census).
    pub effect: Option<FormKey>,
    pub magnitude: f32,
    pub area: u32,
    pub duration: u32,
    /// The subrecord index of the first `CTDA` right after the `EFIT`.
    pub conditions: Option<usize>,
}

/// The effect list of a SPEL, ENCH or ALCH record in stored order. An
/// `EFID` not followed by an `EFIT`, or an `EFIT` of another size, is an
/// error.
pub fn effect_list(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Vec<EffectEntry>> {
    let mut out = Vec::new();
    let n = r.subrecords.len();
    for i in 0..n {
        if r.subrecords[i].signature != *b"EFID" {
            continue;
        }
        let d = sized(r, i, 4)?;
        let effect = order.remap(plugin, u32_at(d, 0), &r.source.file, r.subrecords[i].offset)?;
        if r.subrecords.get(i + 1).map(|s| s.signature) != Some(*b"EFIT") {
            return Err(err(
                r,
                "EffectEntryOrder",
                i,
                "followed by EFIT",
                "another tag",
            ));
        }
        let e = sized(r, i + 1, EFIT_SIZE)?;
        let conditions =
            (r.subrecords.get(i + 2).map(|s| s.signature) == Some(*b"CTDA")).then_some(i + 2);
        out.push(EffectEntry {
            index: i,
            effect,
            magnitude: f32_at(e, 0),
            area: u32_at(e, 4),
            duration: u32_at(e, 8),
            conditions,
        });
    }
    Ok(out)
}

/// The conditions of a run starting at subrecord `first` (an effect entry's
/// or a magic effect's), or none.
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

/// An ingestible (ALCH) as far as the effect model needs: `ENIT` (20
/// bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct Ingestible {
    /// `ENIT` word 0: the value.
    pub value: i32,
    /// `ENIT` word 4: the flags as stored.
    pub flags: u32,
    /// `ENIT` byte 8: the addiction spell (a SPEL where not zero).
    pub addiction: Option<FormKey>,
    /// `ENIT` byte 12: the addiction chance as stored.
    pub addiction_chance: f32,
    /// `ENIT` byte 16 as a FormID (a sound descriptor where not zero).
    pub consume_sound: Option<FormKey>,
}

impl Ingestible {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Self> {
        if r.signature != *b"ALCH" {
            return Err(type_error(r, "ALCH"));
        }
        let i = single(r, b"ENIT")?.ok_or_else(|| {
            Error::new(
                "EffectFieldMissing",
                &r.source.file,
                r.source.offset,
                "ALCH.ENIT",
                "none",
            )
        })?;
        let d = sized(r, i, ALCH_ENIT_SIZE)?;
        let (f, o) = (&r.source.file, r.subrecords[i].offset);
        Ok(Ingestible {
            value: i32::from_le_bytes([d[0], d[1], d[2], d[3]]),
            flags: u32_at(d, 4),
            addiction: order.remap(plugin, u32_at(d, 8), f, o)?,
            addiction_chance: f32_at(d, 12),
            consume_sound: order.remap(plugin, u32_at(d, 16), f, o)?,
        })
    }
}

/// The record types whose effect lists the model applies.
pub const EFFECT_HOLDERS: [&[u8; 4]; 3] = [b"SPEL", b"ENCH", b"ALCH"];

/// Where a spell's `SPIT` holds the word EF1's inputs call the spell's
/// type: byte 8 (word 2). That this word is the type is our reading only,
/// the one the measuring repository's own record reader made for EF1 (no
/// published Fallout 4 page names it): EF1's spells read 0 (a plain spell),
/// 4 (an ability) and 10 (an addiction).
pub const SPELL_TYPE_AT: usize = 8;
/// The `SPIT` type values EF1's spells carried (`SPELL_TYPE_AT`).
pub mod spell_type {
    pub const PLAIN: u32 = 0;
    pub const ABILITY: u32 = 4;
    pub const ADDICTION: u32 = 10;
}

/// A spell's `SPIT` word at [`SPELL_TYPE_AT`], as stored; `None` for a
/// record without a `SPIT` of at least 12 bytes.
pub fn spell_type_word(r: &Record) -> Option<u32> {
    let s = r.subrecords.iter().find(|s| s.signature == *b"SPIT")?;
    let d = r.data(s);
    (d.len() >= SPELL_TYPE_AT + 4).then(|| u32_at(d, SPELL_TYPE_AT))
}

/// The spells an actor base or a race lists (`SPLO`, each a FormID of a
/// SPEL in fopdoc's Fallout New Vegas NPC_ page; 4 bytes in every one of
/// the census), in stored order.
pub fn spell_list(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Vec<FormKey>> {
    let mut out = Vec::new();
    for (i, s) in r.subrecords.iter().enumerate() {
        if s.signature != *b"SPLO" {
            continue;
        }
        let d = sized(r, i, 4)?;
        if let Some(k) = order.remap(plugin, u32_at(d, 0), &r.source.file, s.offset)? {
            out.push(k);
        }
    }
    Ok(out)
}
