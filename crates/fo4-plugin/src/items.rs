//! What the records store about items and inventories, as far as the
//! inventory model of `fo4-vm` needs (`spec/items.md`): the item entries
//! of containers and actor bases (CNTO: an item FormID, then an i32
//! count), leveled item lists (LVLI: LVLD, LVLM, LVLF, LVLG and the LVLO
//! entries with their level, item and count), the value and weight of the
//! item types whose layout is read, an armour's BOD2 slot word, an item's
//! equip type (ETYP), an outfit's items (OTFT INAM) and an actor base's
//! default outfit (DOFT).
//!
//! Every layout here is a format fact from a public source or our own
//! reading of the winning records of one installation (`item_census` of
//! `fo4-vm`, `spec/items-census.txt`); the sources and their scope are in
//! `spec/items.md`. What the game does with these fields (which entries a
//! container holds after a reset, which entry a leveled list gives, what is
//! worn) is behaviour, and each use is a pending rule of `fo4-vm`.
use crate::{FormKey, LoadOrder, Record};
use fo4_core::{Budget, Error, Result};

fn size_error(r: &Record, i: usize, want: &str, found: usize) -> Error {
    Error::new(
        "ItemsFieldSize",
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
                    "DuplicateItemsField",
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

fn form(r: &Record, order: &LoadOrder, plugin: usize, tag: &[u8; 4]) -> Result<Option<FormKey>> {
    match single(r, tag)? {
        Some(i) => {
            let d = sized(r, i, 4)?;
            order.remap(plugin, u32_at(d, 0), &r.source.file, r.subrecords[i].offset)
        }
        None => Ok(None),
    }
}

fn byte(r: &Record, tag: &[u8; 4]) -> Result<Option<u8>> {
    match single(r, tag)? {
        Some(i) => Ok(Some(sized(r, i, 1)?[0])),
        None => Ok(None),
    }
}

/// One item entry of a container or an actor base (CNTO, 8 bytes in all
/// 4,564 of the winning CONT and every NPC_ that has one): the item's
/// FormID as stored and as resolved, and the i32 count.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemEntry {
    pub raw: u32,
    pub item: Option<FormKey>,
    pub count: i32,
}

/// A CONT's or an NPC_'s CNTO entries in stored order (empty when it has
/// none). A COED after an entry (extra data, 12 bytes) is not read.
pub fn item_entries(
    r: &Record,
    order: &LoadOrder,
    plugin: usize,
    b: &Budget,
) -> Result<Vec<ItemEntry>> {
    if r.signature != *b"CONT" && r.signature != *b"NPC_" {
        return Err(type_error(r, "CONT or NPC_"));
    }
    let n = r
        .subrecords
        .iter()
        .filter(|s| s.signature == *b"CNTO")
        .count();
    let mut out = Vec::new();
    b.reserve(&mut out, n, &r.source.file, r.source.offset)?;
    for (i, s) in r.subrecords.iter().enumerate() {
        if s.signature != *b"CNTO" {
            continue;
        }
        let d = sized(r, i, 8)?;
        let raw = u32_at(d, 0);
        out.push(ItemEntry {
            raw,
            item: order.remap(plugin, raw, &r.source.file, s.offset)?,
            count: i32::from_le_bytes([d[4], d[5], d[6], d[7]]),
        });
    }
    Ok(out)
}

/// One LVLO entry of a leveled item list (12 bytes): the level (u16 at 0),
/// the item (FormID at 4), the count (u16 at 8) and the bytes 2, 3, 10 and
/// 11 as stored (`unread`).
#[derive(Debug, Clone, PartialEq)]
pub struct LeveledItemEntry {
    pub level: u16,
    pub raw: u32,
    pub item: Option<FormKey>,
    pub count: u16,
    pub unread: [u8; 4],
}

/// A leveled item list (LVLI): LVLD (u8), LVLM (u8), LVLF (u8), LVLG (a
/// FormID), whether it has LLKC, LVSG or ONAM (not read), and its entries
/// in stored order.
#[derive(Debug, Clone, PartialEq)]
pub struct LeveledItem {
    pub chance_none: Option<u8>,
    pub lvlm: Option<u8>,
    pub flags: Option<u8>,
    pub global: Option<FormKey>,
    /// LLKC, LVSG and ONAM present: fields whose meaning is not read.
    pub unread_fields: Vec<&'static str>,
    pub entries: Vec<LeveledItemEntry>,
}

/// LVLF bit 0: the levels are compared with every entry at or below the
/// level, not only the highest (the source's "calculate from all levels").
pub const LVLF_ALL_LEVELS: u8 = 0x01;
/// LVLF bit 1: each of the count is drawn on its own.
pub const LVLF_EACH: u8 = 0x02;
/// LVLF bit 2: every matching entry is given.
pub const LVLF_USE_ALL: u8 = 0x04;

impl LeveledItem {
    pub fn decode(r: &Record, order: &LoadOrder, plugin: usize, b: &Budget) -> Result<Self> {
        if r.signature != *b"LVLI" {
            return Err(type_error(r, "LVLI"));
        }
        let declared = byte(r, b"LLCT")?;
        let n = r
            .subrecords
            .iter()
            .filter(|s| s.signature == *b"LVLO")
            .count();
        let mut entries = Vec::new();
        b.reserve(&mut entries, n, &r.source.file, r.source.offset)?;
        for (i, s) in r.subrecords.iter().enumerate() {
            if s.signature != *b"LVLO" {
                continue;
            }
            let d = sized(r, i, 12)?;
            let raw = u32_at(d, 4);
            entries.push(LeveledItemEntry {
                level: u16::from_le_bytes([d[0], d[1]]),
                raw,
                item: order.remap(plugin, raw, &r.source.file, s.offset)?,
                count: u16::from_le_bytes([d[8], d[9]]),
                unread: [d[2], d[3], d[10], d[11]],
            });
        }
        if declared.is_some_and(|c| usize::from(c) != entries.len()) {
            return Err(Error::new(
                "ItemsLeveledCount",
                &r.source.file,
                r.source.offset,
                format!("LLCT {declared:?}"),
                entries.len(),
            ));
        }
        let mut unread_fields = Vec::new();
        for (tag, name) in [(b"LLKC", "LLKC"), (b"LVSG", "LVSG"), (b"ONAM", "ONAM")] {
            if r.subrecords.iter().any(|s| s.signature == *tag) {
                unread_fields.push(name);
            }
        }
        Ok(Self {
            chance_none: byte(r, b"LVLD")?,
            lvlm: byte(r, b"LVLM")?,
            flags: byte(r, b"LVLF")?,
            global: form(r, order, plugin, b"LVLG")?,
            unread_fields,
            entries,
        })
    }
}

/// An item's value (in caps) and weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueWeight {
    pub value: i32,
    pub weight: f32,
}

/// The item types whose value and weight are read, and where: DATA's i32
/// at 0 and f32 at 4 (MISC, KEYM, BOOK, NOTE, AMMO: 8 bytes; ARMO: 12
/// bytes), or ALCH's DATA (a 4-byte f32 weight) with ENIT's i32 at 0 (the
/// value). Every other type (WEAP among them) is not read.
pub const VALUE_WEIGHT_TYPES: [&[u8; 4]; 7] = [
    b"MISC", b"KEYM", b"BOOK", b"NOTE", b"AMMO", b"ARMO", b"ALCH",
];

/// The value and weight of an item record of a type in
/// [`VALUE_WEIGHT_TYPES`]: `None` for any other type; an error when the
/// fields are missing, of another size, or the weight is not finite.
pub fn value_weight(r: &Record) -> Result<Option<ValueWeight>> {
    let sig = r.signature;
    if !VALUE_WEIGHT_TYPES.contains(&&sig) {
        return Ok(None);
    }
    let missing = |tag: &str| {
        Error::new(
            "ItemsFieldMissing",
            &r.source.file,
            r.source.offset,
            format!("{}.{tag}", String::from_utf8_lossy(&sig)),
            "absent",
        )
    };
    let data = single(r, b"DATA")?.ok_or_else(|| missing("DATA"))?;
    let (value, weight) = if sig == *b"ALCH" {
        let d = sized(r, data, 4)?;
        let weight = f32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        let e = single(r, b"ENIT")?.ok_or_else(|| missing("ENIT"))?;
        let ed = r.data(&r.subrecords[e]);
        if ed.len() < 4 {
            return Err(size_error(r, e, "at least 4 bytes", ed.len()));
        }
        (i32::from_le_bytes([ed[0], ed[1], ed[2], ed[3]]), weight)
    } else {
        let n = if sig == *b"ARMO" { 12 } else { 8 };
        let d = sized(r, data, n)?;
        (
            i32::from_le_bytes([d[0], d[1], d[2], d[3]]),
            f32::from_le_bytes([d[4], d[5], d[6], d[7]]),
        )
    };
    if !weight.is_finite() {
        return Err(Error::new(
            "ItemsValueNotFinite",
            &r.source.file,
            r.subrecords[data].offset,
            "a finite weight",
            format!("{weight}"),
        ));
    }
    Ok(Some(ValueWeight { value, weight }))
}

/// An armour's (or armour addon's) BOD2 slot word: its first four bytes
/// (`spec/actor.md`); `None` without BOD2.
pub fn slots(r: &Record) -> Result<Option<u32>> {
    match single(r, b"BOD2")? {
        Some(i) => {
            let d = r.data(&r.subrecords[i]);
            if d.len() < 4 {
                return Err(size_error(r, i, "at least 4 bytes", d.len()));
            }
            Ok(Some(u32_at(d, 0)))
        }
        None => Ok(None),
    }
}

/// An item's equip type (ETYP, a FormID of an EQUP); `None` without one.
pub fn equip_type(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Option<FormKey>> {
    form(r, order, plugin, b"ETYP")
}

/// An outfit's items (OTFT INAM: FormIDs, 4n bytes), in stored order.
pub fn outfit_items(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Vec<FormKey>> {
    if r.signature != *b"OTFT" {
        return Err(type_error(r, "OTFT"));
    }
    let Some(i) = single(r, b"INAM")? else {
        return Ok(Vec::new());
    };
    let d = r.data(&r.subrecords[i]);
    if !d.len().is_multiple_of(4) {
        return Err(size_error(r, i, "a multiple of 4 bytes", d.len()));
    }
    let o = r.subrecords[i].offset;
    let mut out = Vec::new();
    for k in (0..d.len()).step_by(4) {
        if let Some(f) = order.remap(plugin, u32_at(d, k), &r.source.file, o)? {
            out.push(f);
        }
    }
    Ok(out)
}

/// What a weapon record says about the ammunition that comes with it, as
/// far as the inventory model reads: its `LNAM` (one 4-byte FormID, a
/// leveled item list in every weapon of the census that has one; AM1 names
/// it the weapon's ammunition list) and whether it carries an object
/// template (`OBTE` or `OBTS`).
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponAmmoList {
    pub list: Option<FormKey>,
    pub templated: bool,
}

/// A weapon's ammunition list (`LNAM`) and object template; an error for
/// another record type, a repeated `LNAM` or one not 4 bytes long.
pub fn weapon_ammo_list(r: &Record, order: &LoadOrder, plugin: usize) -> Result<WeaponAmmoList> {
    if r.signature != *b"WEAP" {
        return Err(type_error(r, "WEAP"));
    }
    let has = |tag: &[u8; 4]| r.subrecords.iter().any(|s| s.signature == *tag);
    Ok(WeaponAmmoList {
        list: form(r, order, plugin, b"LNAM")?,
        templated: has(b"OBTE") || has(b"OBTS"),
    })
}

/// An actor base's default outfit (NPC_ DOFT, a FormID of an OTFT).
pub fn default_outfit(r: &Record, order: &LoadOrder, plugin: usize) -> Result<Option<FormKey>> {
    if r.signature != *b"NPC_" {
        return Err(type_error(r, "NPC_"));
    }
    form(r, order, plugin, b"DOFT")
}
