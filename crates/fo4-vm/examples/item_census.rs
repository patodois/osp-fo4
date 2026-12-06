#![forbid(unsafe_code)]
//! Census of what the records store about items and inventories
//! (`spec/items.md`): the CNTO entries of containers and actor bases, the
//! leveled item lists (LVLD, LVLM, LVLF, LVLG, the LVLO bytes), the value
//! and weight fields of the item types the inventory model reads (and,
//! for comparison, how the four-byte slots of those fields read as an i32
//! and as an f32), BOD2 and ETYP, outfits, the player's base, and the
//! weapons' ammunition lists (WEAP `LNAM`, AM1). OUT.txt
//! holds counts and values only (committed as `spec/items-census.txt`);
//! NAMES.txt (never committed) the editor IDs of the player's base's
//! entries and outfit.
//!
//! ```text
//! item_census MANIFEST OUT.txt [NAMES.txt PLAYER_BASE_EDITOR_ID]
//! ```
use fo4_core::{Budget, Manifest};
use fo4_plugin::{items, typed::Store, FormKey, Record};
use fo4_vm::bind;
use std::{collections::BTreeMap, fmt::Write as _, path::Path};

type E = Box<dyn std::error::Error>;
type Counts = BTreeMap<String, u64>;
fn bump(m: &mut Counts, k: impl Into<String>) {
    *m.entry(k.into()).or_default() += 1;
}

fn sig(s: &[u8; 4]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

fn bucket(n: i64) -> &'static str {
    match n {
        i64::MIN..=-1 => "negative",
        0 => "0",
        1 => "1",
        2..=9 => "2-9",
        10..=99 => "10-99",
        100..=999 => "100-999",
        _ => "1000 or more",
    }
}

/// How a four-byte slot reads: as an f32 that is zero, or finite, normal
/// and within 0 to 10,000 ("a plausible amount"); as an i32 from 0 to
/// 100,000.
fn slot_reads(c: &mut Counts, what: &str, d: &[u8], k: usize) {
    if d.len() < k + 4 {
        return;
    }
    let a = [d[k], d[k + 1], d[k + 2], d[k + 3]];
    let f = f32::from_le_bytes(a);
    let i = i32::from_le_bytes(a);
    let fl = f == 0.0 || (f.is_normal() && (0.0..=10_000.0).contains(&f));
    let il = (0..=100_000).contains(&i);
    bump(
        c,
        format!(
            "{what}\tbytes {k} to {}\tas f32 a plausible amount {}, as i32 0 to 100000 {}",
            k + 3,
            if fl { "yes" } else { "no" },
            if il { "yes" } else { "no" }
        ),
    );
}

fn target(store: &Store, k: &Option<FormKey>) -> String {
    match k {
        Some(k) => store
            .signature(k)
            .map(|s| sig(&s))
            .unwrap_or_else(|| "no winning record".into()),
        None => "zero".into(),
    }
}

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 2 && a.len() != 4 {
        return Err("item_census MANIFEST OUT.txt [NAMES.txt PLAYER_BASE_EDITOR_ID]".into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let mut c = Counts::new();
    let each = |s: &[u8; 4]| -> Vec<FormKey> {
        store
            .winners()
            .filter(|w| !w.deleted && w.signature == *s)
            .map(|w| store.overrides().form_key(w.key, store.order()))
            .collect()
    };
    let read = |k: &FormKey| -> Result<Option<(Record, usize)>, E> {
        Ok(store.raw_with_plugin(k, &Budget::new(max))?)
    };
    // 1. Item entries of containers and actor bases.
    for s in [b"CONT", b"NPC_"] {
        let t = sig(s);
        for k in each(s) {
            let Some((r, p)) = read(&k)? else { continue };
            bump(&mut c, format!("1 {t}\trecords"));
            let templated = r.subrecords.iter().any(|x| x.signature == *b"TPLT");
            match items::item_entries(&r, store.order(), p, &Budget::new(max)) {
                Ok(es) if es.is_empty() => bump(&mut c, format!("1 {t}\tno CNTO")),
                Ok(es) => {
                    bump(&mut c, format!("1 {t}\twith CNTO"));
                    if s == b"NPC_" {
                        bump(
                            &mut c,
                            format!(
                                "1 {t}\twith CNTO\t{}",
                                if templated {
                                    "templated (TPLT)"
                                } else {
                                    "untemplated"
                                }
                            ),
                        );
                    }
                    bump(
                        &mut c,
                        format!("1 {t}\tCNTO per record\t{}", bucket(es.len() as i64)),
                    );
                    for e in &es {
                        bump(&mut c, format!("1 {t}\tCNTO entries"));
                        bump(
                            &mut c,
                            format!("1 {t}\tCNTO item\t{}", target(&store, &e.item)),
                        );
                        bump(
                            &mut c,
                            format!("1 {t}\tCNTO count\t{}", bucket(i64::from(e.count))),
                        );
                    }
                    // COED after a CNTO.
                    let mut prev = [0u8; 4];
                    for x in &r.subrecords {
                        if x.signature == *b"COED" {
                            bump(
                                &mut c,
                                format!(
                                    "1 {t}\tCOED after\t{}\tsize {}",
                                    sig(&prev),
                                    r.data(x).len()
                                ),
                            );
                        }
                        prev = x.signature;
                    }
                }
                Err(e) => bump(&mut c, format!("1 {t}\tCNTO not read\t{}", e.code)),
            }
        }
    }
    // 2. Leveled item lists.
    for k in each(b"LVLI") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "2 LVLI\trecords");
        let l = match items::LeveledItem::decode(&r, store.order(), p, &Budget::new(max)) {
            Ok(l) => l,
            Err(e) => {
                bump(&mut c, format!("2 LVLI\tnot read\t{}", e.code));
                continue;
            }
        };
        let opt = |v: Option<u8>| v.map_or("absent".to_string(), |x| x.to_string());
        bump(&mut c, format!("2 LVLI\tLVLF\t{}", opt(l.flags)));
        let d = match l.chance_none {
            None => "absent".to_string(),
            Some(0) => "0".to_string(),
            Some(100) => "100".to_string(),
            Some(x) if x < 100 => "1 to 99".to_string(),
            Some(_) => "over 100".to_string(),
        };
        bump(&mut c, format!("2 LVLI\tLVLD\t{d}"));
        bump(&mut c, format!("2 LVLI\tLVLM\t{}", opt(l.lvlm)));
        bump(
            &mut c,
            format!(
                "2 LVLI\tLVLG\t{}",
                match &l.global {
                    Some(g) => target(&store, &Some(g.clone())),
                    None => "absent".into(),
                }
            ),
        );
        for f in &l.unread_fields {
            bump(&mut c, format!("2 LVLI\twith\t{f}"));
        }
        bump(
            &mut c,
            format!(
                "2 LVLI\tentries per list\t{}",
                bucket(l.entries.len() as i64)
            ),
        );
        let mut levels = std::collections::BTreeSet::new();
        for e in &l.entries {
            levels.insert(e.level);
            bump(&mut c, "2 LVLO\tentries");
            bump(&mut c, format!("2 LVLO\titem\t{}", target(&store, &e.item)));
            bump(
                &mut c,
                format!("2 LVLO\tlevel\t{}", bucket(i64::from(e.level))),
            );
            bump(
                &mut c,
                format!("2 LVLO\tcount (u16 at 8)\t{}", bucket(i64::from(e.count))),
            );
            for (j, at) in [(0, 2), (1, 3), (2, 10), (3, 11)] {
                bump(
                    &mut c,
                    format!(
                        "2 LVLO\tbyte {at}\t{}",
                        match e.unread[j] {
                            0 => "0".to_string(),
                            x if at == 10 && x <= 100 => "1 to 100".to_string(),
                            _ => "other".to_string(),
                        }
                    ),
                );
            }
        }
        bump(
            &mut c,
            format!(
                "2 LVLI\tdistinct entry levels\t{}",
                bucket(levels.len() as i64)
            ),
        );
    }
    // 3. Value and weight.
    for s in [
        b"MISC", b"KEYM", b"BOOK", b"NOTE", b"AMMO", b"ARMO", b"ALCH", b"WEAP",
    ] {
        let t = sig(s);
        for k in each(s) {
            let Some((r, _)) = read(&k)? else { continue };
            bump(&mut c, format!("3 {t}\trecords"));
            if let Some(x) = r.subrecords.iter().find(|x| x.signature == *b"DATA") {
                let d = r.data(x);
                for at in (0..d.len().min(12)).step_by(4) {
                    slot_reads(&mut c, &format!("3 {t} DATA"), d, at);
                }
            }
            if s == b"ALCH" {
                if let Some(x) = r.subrecords.iter().find(|x| x.signature == *b"ENIT") {
                    slot_reads(&mut c, "3 ALCH ENIT", r.data(x), 0);
                }
            }
            match items::value_weight(&r) {
                Ok(Some(v)) => {
                    bump(&mut c, format!("3 {t}\tread"));
                    bump(
                        &mut c,
                        format!("3 {t}\tvalue\t{}", bucket(i64::from(v.value))),
                    );
                    let w = if v.weight == 0.0 {
                        "0"
                    } else if v.weight < 1.0 {
                        "above 0, below 1"
                    } else if v.weight < 10.0 {
                        "1 to below 10"
                    } else if v.weight < 100.0 {
                        "10 to below 100"
                    } else {
                        "100 or more"
                    };
                    bump(&mut c, format!("3 {t}\tweight\t{w}"));
                }
                Ok(None) => bump(
                    &mut c,
                    format!("3 {t}\tnot a type whose value and weight are read"),
                ),
                Err(e) => bump(&mut c, format!("3 {t}\tnot read\t{}", e.code)),
            }
            let (_, p) = read(&k)?.ok_or("vanished")?;
            if s == b"ARMO" {
                match items::slots(&r) {
                    Ok(Some(w)) => bump(
                        &mut c,
                        format!(
                            "3 ARMO\tBOD2 bits set\t{}",
                            bucket(i64::from(w.count_ones()))
                        ),
                    ),
                    Ok(None) => bump(&mut c, "3 ARMO\tno BOD2"),
                    Err(e) => bump(&mut c, format!("3 ARMO\tBOD2 not read\t{}", e.code)),
                }
            }
            match items::equip_type(&r, store.order(), p) {
                Ok(Some(e)) => bump(&mut c, format!("3 {t}\tETYP\t{}", target(&store, &Some(e)))),
                Ok(None) => bump(&mut c, format!("3 {t}\tETYP\tabsent")),
                Err(e) => bump(&mut c, format!("3 {t}\tETYP not read\t{}", e.code)),
            }
        }
    }
    // 4. Outfits and default outfits.
    for k in each(b"OTFT") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "4 OTFT\trecords");
        match items::outfit_items(&r, store.order(), p) {
            Ok(v) => {
                for i in v {
                    bump(
                        &mut c,
                        format!("4 OTFT\titem\t{}", target(&store, &Some(i))),
                    );
                }
            }
            Err(e) => bump(&mut c, format!("4 OTFT\tnot read\t{}", e.code)),
        }
    }
    for k in each(b"NPC_") {
        let Some((r, p)) = read(&k)? else { continue };
        match items::default_outfit(&r, store.order(), p) {
            Ok(Some(o)) => bump(
                &mut c,
                format!("4 NPC_\tDOFT\t{}", target(&store, &Some(o))),
            ),
            Ok(None) => bump(&mut c, "4 NPC_\tDOFT\tabsent"),
            Err(e) => bump(&mut c, format!("4 NPC_\tDOFT not read\t{}", e.code)),
        }
    }
    // 6. The weapons' ammunition lists (LNAM), as `--item-weapon-ammo-list`
    // reads them (AM1): present or not, object template, the list's flags,
    // its entries' byte 10, and whether its kinds are the weapon's own.
    for k in each(b"WEAP") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "6 WEAP	records");
        let l = match items::weapon_ammo_list(&r, store.order(), p) {
            Ok(l) => l,
            Err(e) => {
                bump(&mut c, format!("6 WEAP	LNAM not read	{}", e.code));
                continue;
            }
        };
        let tpl = if l.templated {
            "templated"
        } else {
            "untemplated"
        };
        let Some(list) = l.list else {
            bump(&mut c, format!("6 WEAP	LNAM absent	{tpl}"));
            bump(&mut c, "6 WEAP	AM1 reading	no LNAM: no ammo (measured)");
            continue;
        };
        let t = target(&store, &Some(list.clone()));
        bump(&mut c, format!("6 WEAP	LNAM {t}	{tpl}"));
        let Some((lr, lp)) = read(&list)? else {
            continue;
        };
        let Ok(li) = items::LeveledItem::decode(&lr, store.order(), lp, &Budget::new(max)) else {
            bump(&mut c, "6 WEAP LNAM list	not read");
            continue;
        };
        let flags = li.flags.unwrap_or(0);
        bump(&mut c, format!("6 WEAP LNAM list	LVLF	{flags}"));
        let use_all = flags & items::LVLF_USE_ALL != 0;
        bump(
            &mut c,
            format!(
                "6 WEAP	AM1 reading	{}",
                if l.templated && !use_all {
                    "drawn (measured)"
                } else {
                    "open: untemplated or use-all (pending)"
                }
            ),
        );
        for e in &li.entries {
            let b = e.unread[2];
            let band = match b {
                0 => "0",
                1..=100 => "1 to 100",
                _ => "above 100",
            };
            bump(&mut c, format!("6 WEAP LNAM list	entry byte 10	{band}"));
            bump(
                &mut c,
                format!("6 WEAP LNAM list	entry	{}", target(&store, &e.item)),
            );
        }
        for (f, what) in [
            (li.global.is_some(), "LVLG"),
            (li.lvlm.unwrap_or(0) != 0, "LVLM not zero"),
            (li.chance_none.unwrap_or(0) != 0, "LVLD not zero"),
        ] {
            if f {
                bump(&mut c, format!("6 WEAP LNAM list	has	{what}"));
            }
        }
        for u in &li.unread_fields {
            bump(&mut c, format!("6 WEAP LNAM list	has	{u}"));
        }
        // The ammo kinds the list can give (through nested lists) against
        // the weapon's own (DNAM).
        let own = fo4_plugin::damage::Weapon::decode(&r, store.order(), p, &Budget::new(max))
            .ok()
            .and_then(|w| w.ammo);
        let mut kinds = std::collections::BTreeSet::new();
        let mut todo = vec![(list, 0usize)];
        let mut deep = false;
        while let Some((x, d)) = todo.pop() {
            if d > 8 {
                deep = true;
                continue;
            }
            let Some((xr, xp)) = read(&x)? else { continue };
            let Ok(xl) = items::LeveledItem::decode(&xr, store.order(), xp, &Budget::new(max))
            else {
                continue;
            };
            for e in xl.entries {
                let Some(i) = e.item else { continue };
                if store.signature(&i) == Some(*b"LVLI") {
                    todo.push((i, d + 1));
                } else {
                    kinds.insert(i);
                }
            }
        }
        let kind = match (&own, kinds.len()) {
            _ if deep => "nested deeper than 8",
            (_, 0) => "gives no item",
            (None, _) => "the weapon names no own ammo",
            (Some(o), 1) if kinds.contains(o) => "one kind, the weapon's own",
            (Some(_), 1) => "one kind, another than the weapon's own",
            (Some(o), _) if kinds.contains(o) => "several kinds, the weapon's own among them",
            (Some(_), _) => "several kinds, none the weapon's own",
        };
        bump(&mut c, format!("6 WEAP LNAM list	kinds	{kind}"));
    }
    // 5. The player's base (named by the caller), counts only here.
    let mut names = String::new();
    if a.len() == 4 {
        let edid = |k: &FormKey| -> String {
            store
                .raw(k, &Budget::new(max))
                .ok()
                .flatten()
                .and_then(|r| bind::editor_id(&r))
                .unwrap_or_else(|| "-".into())
        };
        let base = each(b"NPC_")
            .into_iter()
            .find(|k| edid(k) == a[3])
            .ok_or("the player's base editor ID names no winning NPC_")?;
        let (r, p) = read(&base)?.ok_or("the player's base could not be read")?;
        let es = items::item_entries(&r, store.order(), p, &Budget::new(max))?;
        bump(
            &mut c,
            format!("5 player's base\tCNTO entries\t{}", es.len()),
        );
        for e in &es {
            let t = target(&store, &e.item);
            bump(&mut c, format!("5 player's base\tCNTO item\t{t}"));
            let vw = match &e.item {
                Some(i) => match read(i)? {
                    Some((ir, _)) => match items::value_weight(&ir) {
                        Ok(Some(v)) => format!("value {} weight {}", v.value, v.weight),
                        Ok(None) => "value and weight not read for the type".into(),
                        Err(e) => format!("not read: {}", e.code),
                    },
                    None => "unreadable".into(),
                },
                None => "zero".into(),
            };
            let _ = writeln!(
                names,
                "player CNTO {} x{} ({t}) {vw}",
                e.item.as_ref().map(edid).unwrap_or_default(),
                e.count
            );
        }
        let tpl = r.subrecords.iter().any(|x| x.signature == *b"TPLT");
        bump(&mut c, format!("5 player's base\ttemplated\t{tpl}"));
        match items::default_outfit(&r, store.order(), p)? {
            Some(o) => {
                bump(&mut c, "5 player's base\tDOFT\tpresent");
                if let Some((or, op)) = read(&o)? {
                    let its = items::outfit_items(&or, store.order(), op)?;
                    bump(
                        &mut c,
                        format!("5 player's base\toutfit items\t{}", its.len()),
                    );
                    for i in its {
                        let _ = writeln!(
                            names,
                            "player outfit {} ({})",
                            edid(&i),
                            target(&store, &Some(i.clone()))
                        );
                    }
                }
            }
            None => bump(&mut c, "5 player's base\tDOFT\tabsent"),
        }
        std::fs::write(&a[2], names)?;
    }
    let mut out = String::from(
        "# item_census: counts and values only (spec/items.md). Sections: 1 CNTO of CONT and NPC_; 2 leveled item lists\n# (LVLI, LVLO); 3 value and weight fields and the four-byte slots' readings, BOD2, ETYP; 4 outfits; 5 the player's base;\n# 6 the weapons' ammunition lists (WEAP LNAM, AM1).\n",
    );
    for (k, v) in &c {
        let _ = writeln!(out, "{v}\t{k}");
    }
    std::fs::write(&a[1], out)?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("item_census: {e}");
        std::process::exit(1);
    }
}
