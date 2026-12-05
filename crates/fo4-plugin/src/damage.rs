//! What the records store about damage, as far as the damage model of
//! `fo4-vm` needs (`spec/damage.md`): a weapon's ammunition and base damage
//! (WEAP `DNAM`), its typed damage (WEAP `DAMA`), its critical words
//! (`CRDT`, kept as read), an armour's rating (ARMO `FNAM`) and typed
//! resistances (ARMO `DAMA`), a damage type's resistance actor value and
//! spell (DMGT `DNAM`), an ammunition's projectile (AMMO `DNAM`), and
//! whether a weapon or an armour carries an object template (`OBTE`,
//! `OBTS`), whose modifications change the instance in ways not read here.
//!
//! DMGT `DNAM` is 8 bytes in fopdoc's Fallout 4 page with its meaning
//! unknown; every other layout here is our own reading of the winning
//! records of one installation (`damage_census` of `fo4-vm`,
//! `spec/damage-census.txt`): each field is read only as far as the census
//! bands support it, and the bytes around it are kept as stored. What the
//! game does with these numbers is behaviour, and each use is a pending or
//! measured rule of `fo4-vm`.
use crate::{FormKey, LoadOrder, Record};
use fo4_core::{Budget, Error, Result};

fn size_error(r: &Record, i: usize, want: &str, found: usize) -> Error {
    Error::new(
        "DamageFieldSize",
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
                    "DuplicateDamageField",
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

fn sized(r: &Record, i: usize, n: usize) -> Result<&[u8]> {
    let d = r.data(&r.subrecords[i]);
    if d.len() != n {
        return Err(size_error(r, i, &format!("{n} bytes"), d.len()));
    }
    Ok(d)
}

fn u32_at(d: &[u8], k: usize) -> u32 {
    u32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}

fn f32_at(d: &[u8], k: usize) -> f32 {
    f32::from_le_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]])
}

fn has(r: &Record, tag: &[u8; 4]) -> bool {
    r.subrecords.iter().any(|s| s.signature == *tag)
}

/// One typed amount (`DAMA`, 8 bytes an entry in every winning WEAP and
/// ARMO that has one): a damage type's FormID (a DMGT in every entry of
/// the census) and a u32 amount: the weapon's damage of that type, the
/// armour's resistance to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub raw: u32,
    pub damage_type: Option<FormKey>,
    pub amount: u32,
}

fn typed(r: &Record, order: &LoadOrder, plugin: usize, b: &Budget) -> Result<Vec<Typed>> {
    let Some(i) = single(r, b"DAMA")? else {
        return Ok(Vec::new());
    };
    let d = r.data(&r.subrecords[i]);
    if !d.len().is_multiple_of(8) {
        return Err(size_error(r, i, "a multiple of 8 bytes", d.len()));
    }
    let mut out = Vec::new();
    b.reserve(&mut out, d.len() / 8, &r.source.file, r.source.offset)?;
    for k in (0..d.len()).step_by(8) {
        let raw = u32_at(d, k);
        out.push(Typed {
            raw,
            damage_type: order.remap(plugin, raw, &r.source.file, r.subrecords[i].offset)?,
            amount: u32_at(d, k + 4),
        });
    }
    Ok(out)
}

/// The size of WEAP `DNAM` in every winning weapon of the census.
pub const WEAPON_DNAM_SIZE: usize = 132;
/// Where WEAP `DNAM` holds the base damage: a u16 at byte 67 (our reading:
/// 0 in the weapons whose damage is all typed, the band of small whole
/// numbers elsewhere; `spec/damage.md`).
pub const WEAPON_BASE_DAMAGE_AT: usize = 67;

/// A weapon (WEAP) as far as damage needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Weapon {
    /// `DNAM` bytes 0 to 3: the ammunition's FormID (an AMMO in every
    /// weapon of the census whose word is not zero).
    pub ammo: Option<FormKey>,
    /// `DNAM` u16 at 67: the base damage as stored.
    pub base_damage: u16,
    /// `DAMA`: damage of other types, in stored order.
    pub typed: Vec<Typed>,
    /// `CRDT` (12 bytes): two f32 and a FormID (a SPEL where not zero), kept
    /// as read; what they do is not read.
    pub critical: Option<(f32, f32, Option<FormKey>)>,
    /// The weapon carries an object template (`OBTE` or `OBTS`): the
    /// instance the game makes may differ from the record.
    pub templated: bool,
    /// `DNAM` as stored (the fields not read).
    pub dnam: Vec<u8>,
}

impl Weapon {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize, b: &Budget) -> Result<Self> {
        if r.signature != *b"WEAP" {
            return Err(type_error(r, "WEAP"));
        }
        let i = single(r, b"DNAM")?.ok_or_else(|| {
            Error::new(
                "DamageFieldMissing",
                &r.source.file,
                r.source.offset,
                "WEAP.DNAM",
                "none",
            )
        })?;
        let d = sized(r, i, WEAPON_DNAM_SIZE)?;
        let ammo = order.remap(plugin, u32_at(d, 0), &r.source.file, r.subrecords[i].offset)?;
        let k = WEAPON_BASE_DAMAGE_AT;
        let base_damage = u16::from_le_bytes([d[k], d[k + 1]]);
        let mut dnam = Vec::new();
        b.reserve(&mut dnam, d.len(), &r.source.file, r.source.offset)?;
        dnam.extend_from_slice(d);
        let critical = match single(r, b"CRDT")? {
            Some(j) => {
                let c = sized(r, j, 12)?;
                Some((
                    f32_at(c, 0),
                    f32_at(c, 4),
                    order.remap(plugin, u32_at(c, 8), &r.source.file, r.subrecords[j].offset)?,
                ))
            }
            None => None,
        };
        Ok(Weapon {
            ammo,
            base_damage,
            typed: typed(r, order, plugin, b)?,
            critical,
            templated: has(r, b"OBTE") || has(r, b"OBTS"),
            dnam,
        })
    }
}

/// An armour (ARMO) as far as damage needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Armour {
    /// `FNAM` (8 bytes) u16 at 0: the armour rating as stored. Bytes 2 to
    /// 7 are kept as stored (`fnam_rest`).
    pub rating: u16,
    pub fnam_rest: [u8; 6],
    /// `DAMA`: resistances to damage types, in stored order.
    pub typed: Vec<Typed>,
    /// The armour carries an object template (`OBTE` or `OBTS`).
    pub templated: bool,
}

impl Armour {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize, b: &Budget) -> Result<Self> {
        if r.signature != *b"ARMO" {
            return Err(type_error(r, "ARMO"));
        }
        let (rating, fnam_rest) = match single(r, b"FNAM")? {
            Some(i) => {
                let d = sized(r, i, 8)?;
                (
                    u16::from_le_bytes([d[0], d[1]]),
                    [d[2], d[3], d[4], d[5], d[6], d[7]],
                )
            }
            None => (0, [0; 6]),
        };
        Ok(Armour {
            rating,
            fnam_rest,
            typed: typed(r, order, plugin, b)?,
            templated: has(r, b"OBTE") || has(r, b"OBTS"),
        })
    }
}

/// A damage type (DMGT `DNAM`, 8 bytes): a first word kept as stored and a
/// spell (a SPEL where not zero). The first word is a FormID of an AVIF in
/// one damage type of the census; in the other seven it is a number below
/// 0x30 that names no AVIF of the load order (perhaps an actor value
/// index; not established), so the damage type's resistance is named by
/// the caller, not read.
#[derive(Debug, Clone, PartialEq)]
pub struct DamageType {
    pub word0: u32,
    pub spell: Option<FormKey>,
}

impl DamageType {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Self> {
        if r.signature != *b"DMGT" {
            return Err(type_error(r, "DMGT"));
        }
        let i = single(r, b"DNAM")?.ok_or_else(|| {
            Error::new(
                "DamageFieldMissing",
                &r.source.file,
                r.source.offset,
                "DMGT.DNAM",
                "none",
            )
        })?;
        let d = sized(r, i, 8)?;
        let off = r.subrecords[i].offset;
        Ok(DamageType {
            word0: u32_at(d, 0),
            spell: order.remap(plugin, u32_at(d, 4), &r.source.file, off)?,
        })
    }
}

/// An ammunition (AMMO `DNAM`, 16 bytes): the projectile (a PROJ in every
/// ammunition of the census but one whose word is zero); bytes 4 to 15
/// kept as stored. The record stores no damage of its own that the census
/// found.
#[derive(Debug, Clone, PartialEq)]
pub struct Ammo {
    pub projectile: Option<FormKey>,
    pub rest: [u8; 12],
}

impl Ammo {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Option<Self>> {
        if r.signature != *b"AMMO" {
            return Err(type_error(r, "AMMO"));
        }
        let Some(i) = single(r, b"DNAM")? else {
            return Ok(None);
        };
        let d = sized(r, i, 16)?;
        let mut rest = [0u8; 12];
        rest.copy_from_slice(&d[4..16]);
        Ok(Some(Ammo {
            projectile: order.remap(
                plugin,
                u32_at(d, 0),
                &r.source.file,
                r.subrecords[i].offset,
            )?,
            rest,
        }))
    }
}
