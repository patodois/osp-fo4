//! What the records store about an actor's values and level, as far as the
//! actor-value store of `fo4-vm` needs (`spec/actor-values.md`): the
//! actor-value records (AVIF NAM0, AVFL, NAM1), the property lists of
//! races and actor bases (PRPS: an actor-value FormID, then an f32), and
//! the level words of an actor base's ACBS. Every layout here is our own
//! reading of the winning records of one installation (`av_census` of
//! `fo4-vm`), as `spec/actor.md` established the other ACBS words; what
//! the game does with them is behaviour, and each use is a pending rule.
use crate::{FormKey, LoadOrder, Record};
use fo4_core::{Budget, Error, Result};

fn size_error(r: &Record, i: usize, want: &str, found: usize) -> Error {
    Error::new(
        "StatsFieldSize",
        &r.source.file,
        r.subrecords[i].offset,
        format!(
            "{}.{} of {want}",
            String::from_utf8_lossy(&r.signature),
            String::from_utf8_lossy(&r.subrecords[i].signature)
        ),
        found,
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

/// The only subrecord `tag` of a record, an error when it repeats.
fn single(r: &Record, tag: &[u8; 4]) -> Result<Option<usize>> {
    let mut found = None;
    for (i, s) in r.subrecords.iter().enumerate() {
        if s.signature == *tag {
            if found.is_some() {
                return Err(Error::new(
                    "DuplicateStatsField",
                    &r.source.file,
                    s.offset,
                    "at most one",
                    String::from_utf8_lossy(tag),
                ));
            }
            found = Some(i);
        }
    }
    Ok(found)
}

fn word(r: &Record, tag: &[u8; 4]) -> Result<Option<u32>> {
    let Some(i) = single(r, tag)? else {
        return Ok(None);
    };
    let d = r.data(&r.subrecords[i]);
    let a: [u8; 4] = d
        .try_into()
        .map_err(|_| size_error(r, i, "4 bytes", d.len()))?;
    Ok(Some(u32::from_le_bytes(a)))
}

/// One entry of a PRPS list: the actor value's FormID as stored and as
/// resolved through the record's plugin, and the value.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub raw: u32,
    pub actor_value: Option<FormKey>,
    pub value: f32,
}

/// A record's PRPS (one per record measured on RACE and NPC_): pairs of a
/// four-byte actor-value FormID and an f32, in stored order. `None` when
/// the record has none; an error when its size is not a multiple of 8 or
/// a value is not finite.
pub fn properties(
    r: &Record,
    order: &LoadOrder,
    plugin: usize,
    b: &Budget,
) -> Result<Option<Vec<Property>>> {
    let Some(i) = single(r, b"PRPS")? else {
        return Ok(None);
    };
    let d = r.data(&r.subrecords[i]);
    if !d.len().is_multiple_of(8) {
        return Err(size_error(r, i, "a multiple of 8 bytes", d.len()));
    }
    let o = r.subrecords[i].offset;
    let mut out = Vec::new();
    b.reserve(&mut out, d.len() / 8, &r.source.file, o)?;
    for p in d.as_chunks::<8>().0 {
        let raw = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        let value = f32::from_le_bytes([p[4], p[5], p[6], p[7]]);
        if !value.is_finite() {
            return Err(Error::new(
                "StatsValueNotFinite",
                &r.source.file,
                o,
                "a finite f32",
                format!("{value}"),
            ));
        }
        out.push(Property {
            raw,
            actor_value: order.remap(plugin, raw, &r.source.file, o)?,
            value,
        });
    }
    Ok(Some(out))
}

/// An actor-value record (AVIF): NAM0, a four-byte f32 in all 433 winning
/// records; AVFL, a four-byte word of bits in all 433; NAM1, a four-byte
/// word (8 or 9 in all 389 that carry it). Which of them the game reads as
/// the value an actor starts with is behaviour (`av_base_avif_default_v1`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorValueInfo {
    pub default: Option<f32>,
    pub flags: Option<u32>,
    pub kind: Option<u32>,
}
impl ActorValueInfo {
    pub fn decode(r: &Record) -> Result<Self> {
        if r.signature != *b"AVIF" {
            return Err(type_error(r, "AVIF"));
        }
        let default = word(r, b"NAM0")?.map(f32::from_bits);
        if default.is_some_and(|v| !v.is_finite()) {
            return Err(Error::new(
                "StatsValueNotFinite",
                &r.source.file,
                r.source.offset,
                "a finite AVIF NAM0",
                "not finite",
            ));
        }
        Ok(Self {
            default,
            flags: word(r, b"AVFL")?,
            kind: word(r, b"NAM1")?,
        })
    }
}

/// The level words of an actor base's ACBS (20 bytes in all 4,363 winning
/// NPC_): the flag word at 0, the u16 at 6, the u16 at 8 and the u16 at 10,
/// with the template flags at 14 (`spec/actor.md`), the race (RNAM) and
/// the template (TPLT). What the words mean is read by rules in `fo4-vm`
/// (`av_level_*`): the census shows the u16 at 6 a small level when flag
/// bit 7 is clear and a multiple of the player's level in thousandths when
/// it is set (`spec/actor-values.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorLevel {
    pub flags: u32,
    pub level: u16,
    pub calc_min: u16,
    pub calc_max: u16,
    pub template_flags: u16,
    pub race: Option<FormKey>,
    pub template: Option<FormKey>,
}

/// ACBS flag bit 7: the u16 at 6 is read relative to the player's level.
pub const LEVEL_RELATIVE: u32 = 0x80;

impl ActorLevel {
    /// `None` when the NPC_ has no ACBS.
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Option<Self>> {
        if r.signature != *b"NPC_" {
            return Err(type_error(r, "NPC_"));
        }
        let Some(i) = single(r, b"ACBS")? else {
            return Ok(None);
        };
        let v = r.data(&r.subrecords[i]);
        if v.len() != 20 {
            return Err(size_error(r, i, "20 bytes", v.len()));
        }
        let u16_at = |k: usize| u16::from_le_bytes([v[k], v[k + 1]]);
        let form = |tag: &[u8; 4]| -> Result<Option<FormKey>> {
            match single(r, tag)? {
                Some(j) => {
                    let d = r.data(&r.subrecords[j]);
                    let a: [u8; 4] = d
                        .try_into()
                        .map_err(|_| size_error(r, j, "4 bytes", d.len()))?;
                    order.remap(
                        plugin,
                        u32::from_le_bytes(a),
                        &r.source.file,
                        r.subrecords[j].offset,
                    )
                }
                None => Ok(None),
            }
        };
        Ok(Some(Self {
            flags: u32::from_le_bytes([v[0], v[1], v[2], v[3]]),
            level: u16_at(6),
            calc_min: u16_at(8),
            calc_max: u16_at(10),
            template_flags: u16_at(14),
            race: form(b"RNAM")?,
            template: form(b"TPLT")?,
        }))
    }
    /// Flag bit 7 ([`LEVEL_RELATIVE`]).
    pub fn relative(&self) -> bool {
        self.flags & LEVEL_RELATIVE != 0
    }
}

/// The value of one game setting (GMST) DATA read as an f32, for reports:
/// `None` when the record is not a GMST or its DATA is not four bytes.
pub fn setting_f32(r: &Record) -> Option<f32> {
    if r.signature != *b"GMST" {
        return None;
    }
    let s = r.subrecords.iter().find(|s| s.signature == *b"DATA")?;
    let a: [u8; 4] = r.data(s).try_into().ok()?;
    Some(f32::from_le_bytes(a))
}
