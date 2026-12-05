#![forbid(unsafe_code)]
//! Census of what the records store about damage (`spec/damage.md`): the
//! weapon fields the damage model reads (WEAP `DNAM` ammunition and base
//! damage, `DAMA`, `CRDT`, object templates) with the bands that place the
//! base damage, the armours' `FNAM` and `DAMA`, the damage types (DMGT
//! `DNAM`) and the actor values they name, the ammunition's projectile,
//! the game settings that hold E2's four numbers, and the placed actors'
//! record flag 0x200. OUT.txt holds counts and values only (committed as
//! `spec/damage-census.txt`); NAMES.txt (never committed) the editor IDs
//! behind them.
//!
//! ```text
//! damage_census MANIFEST OUT.txt NAMES.txt [PLAYER_BASE_EDITOR_ID [RESISTANCE_AVIF...]]
//! ```
use fo4_core::{Budget, Manifest};
use fo4_plugin::{damage, stats, typed::Store, FormKey, Record};
use fo4_vm::bind;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::Path,
};

type E = Box<dyn std::error::Error>;
type Counts = BTreeMap<String, u64>;
fn bump(m: &mut Counts, k: impl Into<String>) {
    *m.entry(k.into()).or_default() += 1;
}

fn sig(s: &[u8; 4]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

fn band(n: i64) -> &'static str {
    match n {
        i64::MIN..=-1 => "negative",
        0 => "0",
        1..=9 => "1-9",
        10..=99 => "10-99",
        100..=255 => "100-255",
        256..=999 => "256-999",
        _ => "1000 or more",
    }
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
    if a.len() < 3 {
        return Err(
            "damage_census MANIFEST OUT.txt NAMES.txt [PLAYER_BASE_EDITOR_ID [RESISTANCE_AVIF...]]"
                .into(),
        );
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let mut c = Counts::new();
    let mut names = String::new();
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
    let edid = |r: &Record| bind::editor_id(r).unwrap_or_else(|| "-".into());

    // 1. Weapons.
    for k in each(b"WEAP") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "1 WEAP\trecords");
        let w = match damage::Weapon::decode(&r, store.order(), p, &Budget::new(max)) {
            Ok(w) => w,
            Err(e) => {
                bump(&mut c, format!("1 WEAP\tnot read\t{}", e.code));
                continue;
            }
        };
        bump(
            &mut c,
            format!("1 WEAP\tDNAM ammunition\t{}", target(&store, &w.ammo)),
        );
        bump(
            &mut c,
            format!(
                "1 WEAP\tDNAM u16 at 67 (base damage)\t{}",
                band(i64::from(w.base_damage))
            ),
        );
        if w.base_damage > 255 {
            bump(
                &mut c,
                "1 WEAP\tDNAM byte 68 not zero (the u16 is wider than a byte)",
            );
        }
        let d = &w.dnam;
        if d[66] != 0 {
            bump(&mut c, "1 WEAP\tDNAM byte 66 not zero");
        }
        if d[69] != 0 {
            bump(&mut c, "1 WEAP\tDNAM byte 69 not zero");
        }
        let typed_only = w.base_damage == 0 && !w.typed.is_empty();
        bump(
            &mut c,
            format!(
                "1 WEAP\tbase damage and DAMA\t{}",
                match (w.base_damage == 0, w.typed.is_empty()) {
                    (true, true) => "base 0, no DAMA",
                    (true, false) => "base 0, DAMA (typed damage only)",
                    (false, true) => "base above 0, no DAMA",
                    (false, false) => "base above 0 and DAMA",
                }
            ),
        );
        bump(
            &mut c,
            format!("1 WEAP\tDAMA entries\t{}", band(w.typed.len() as i64)),
        );
        for t in &w.typed {
            bump(
                &mut c,
                format!(
                    "1 WEAP\tDAMA damage type\t{}",
                    target(&store, &t.damage_type)
                ),
            );
            bump(
                &mut c,
                format!("1 WEAP\tDAMA amount\t{}", band(i64::from(t.amount))),
            );
        }
        match &w.critical {
            Some((_, _, s)) => bump(&mut c, format!("1 WEAP\tCRDT spell\t{}", target(&store, s))),
            None => bump(&mut c, "1 WEAP\tno CRDT"),
        }
        bump(
            &mut c,
            format!(
                "1 WEAP\tobject template\t{}",
                if w.templated { "yes" } else { "no" }
            ),
        );
        let _ = writeln!(
            names,
            "WEAP\t{}\t{}\tbase {}\ttyped {}\t{}",
            bind::record_key(&k),
            edid(&r),
            w.base_damage,
            w.typed.len(),
            if typed_only { "typed only" } else { "" }
        );
    }

    // 2. Armours.
    for k in each(b"ARMO") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "2 ARMO\trecords");
        let x = match damage::Armour::decode(&r, store.order(), p, &Budget::new(max)) {
            Ok(x) => x,
            Err(e) => {
                bump(&mut c, format!("2 ARMO\tnot read\t{}", e.code));
                continue;
            }
        };
        bump(
            &mut c,
            format!(
                "2 ARMO\tFNAM u16 at 0 (rating)\t{}",
                band(i64::from(x.rating))
            ),
        );
        if x.fnam_rest[..2] != [0, 0] {
            bump(&mut c, "2 ARMO\tFNAM bytes 2 and 3 not zero");
        }
        if x.fnam_rest[2..] != [0, 0, 0, 0] {
            bump(&mut c, "2 ARMO\tFNAM bytes 4 to 7 not zero");
        }
        bump(
            &mut c,
            format!("2 ARMO\tDAMA entries\t{}", band(x.typed.len() as i64)),
        );
        for t in &x.typed {
            bump(
                &mut c,
                format!(
                    "2 ARMO\tDAMA damage type\t{}",
                    target(&store, &t.damage_type)
                ),
            );
            bump(
                &mut c,
                format!("2 ARMO\tDAMA amount\t{}", band(i64::from(t.amount))),
            );
        }
        bump(
            &mut c,
            format!(
                "2 ARMO\tobject template\t{}",
                if x.templated { "yes" } else { "no" }
            ),
        );
        let _ = writeln!(
            names,
            "ARMO\t{}\t{}\trating {}\ttyped {}",
            bind::record_key(&k),
            edid(&r),
            x.rating,
            x.typed.len()
        );
    }

    // 3. Damage types and the actor values they name.
    // The resistance actor values, as the caller names them (the records
    // do not say which they are).
    let mut resists = BTreeSet::new();
    for x in a.iter().skip(4) {
        let k = fo4_vm::data::key_record(x)
            .or_else(|| fo4_vm::player::parse_key(x))
            .ok_or("a resistance actor value is given as plugin.esm:0001ABCD")?;
        if let Some((ar, _)) = read(&k)? {
            match stats::ActorValueInfo::decode(&ar) {
                Ok(i) => bump(
                    &mut c,
                    format!(
                        "3 the caller's resistance actor values\tAVIF NAM0\t{}",
                        i.default.map_or("absent".into(), |v| v.to_string())
                    ),
                ),
                Err(e) => bump(
                    &mut c,
                    format!(
                        "3 the caller's resistance actor values\tnot an AVIF\t{}",
                        e.code
                    ),
                ),
            }
        }
        resists.insert(k);
    }
    for k in each(b"AVIF") {
        let Some((r, _)) = read(&k)? else { continue };
        let d = stats::ActorValueInfo::decode(&r)
            .ok()
            .and_then(|i| i.default);
        let _ = writeln!(
            names,
            "AVIF\t{}\t{}\tNAM0 {:?}",
            bind::record_key(&k),
            edid(&r),
            d
        );
    }
    for k in each(b"DMGT") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "3 DMGT\trecords");
        let t = match damage::DamageType::decode(&r, store.order(), p) {
            Ok(t) => t,
            Err(e) => {
                bump(&mut c, format!("3 DMGT\tnot read\t{}", e.code));
                continue;
            }
        };
        let w0 = store
            .order()
            .remap(p, t.word0, &r.source.file, 0)
            .ok()
            .flatten();
        let resolved = target(&store, &w0);
        bump(
            &mut c,
            format!(
                "3 DMGT\tDNAM word 0\t{}, resolved as a FormID: {resolved}",
                if t.word0 < 0x30 {
                    "below 0x30"
                } else {
                    "0x30 or more"
                }
            ),
        );
        bump(
            &mut c,
            format!("3 DMGT\tDNAM word 1 (spell)\t{}", target(&store, &t.spell)),
        );
        let mut av = "-".to_string();
        if resolved == "AVIF" {
            if let Some((ar, _)) = read(w0.as_ref().expect("resolved"))? {
                av = edid(&ar);
            }
        }
        let _ = writeln!(
            names,
            "DMGT\t{}\t{}\tword0 {:#x} {}\tspell {}",
            bind::record_key(&k),
            edid(&r),
            t.word0,
            av,
            t.spell.as_ref().map(bind::record_key).unwrap_or_default()
        );
    }
    // Who lists the resistance actor values (PRPS of races and actor bases).
    for s in [b"RACE", b"NPC_"] {
        for k in each(s) {
            let Some((r, p)) = read(&k)? else { continue };
            let Ok(Some(list)) = stats::properties(&r, store.order(), p, &Budget::new(max)) else {
                continue;
            };
            let mut n = 0;
            for x in &list {
                if x.actor_value.as_ref().is_some_and(|v| resists.contains(v)) {
                    n += 1;
                    bump(
                        &mut c,
                        format!(
                            "3 {}\tPRPS of a resistance actor value\t{}",
                            sig(s),
                            band(x.value as i64)
                        ),
                    );
                }
            }
            if n > 0 {
                bump(
                    &mut c,
                    format!("3 {}\trecords listing a resistance actor value", sig(s)),
                );
            }
        }
    }

    // 4. Ammunition.
    for k in each(b"AMMO") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "4 AMMO\trecords");
        match damage::Ammo::decode(&r, store.order(), p) {
            Ok(Some(x)) => bump(
                &mut c,
                format!("4 AMMO\tDNAM projectile\t{}", target(&store, &x.projectile)),
            ),
            Ok(None) => bump(&mut c, "4 AMMO\tno DNAM"),
            Err(e) => bump(&mut c, format!("4 AMMO\tnot read\t{}", e.code)),
        }
    }

    // 5. Game settings holding E2's numbers (fopdoc: an editor ID starting
    // with f holds an f32).
    let e2: [(f32, &str); 4] = [
        (0.15, "0.15 (E2's damage factor)"),
        (0.365, "0.365 (E2's reduction exponent)"),
        (0.05, "0.05 (E2's lower bound)"),
        (0.99, "0.99 (E2's upper bound)"),
    ];
    for k in each(b"GMST") {
        let Some(r) = store.raw(&k, &Budget::new(max))? else {
            continue;
        };
        let ed = edid(&r);
        if !ed.starts_with('f') {
            continue;
        }
        let Some(s) = r.subrecords.iter().find(|s| s.signature == *b"DATA") else {
            continue;
        };
        let d = r.data(s);
        if d.len() != 4 {
            continue;
        }
        let v = f32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        for (x, label) in e2 {
            if v == x {
                bump(&mut c, format!("5 GMST\tfloat settings equal to {label}"));
                let _ = writeln!(names, "GMST\t{}\t{ed}\t{v}", bind::record_key(&k));
            }
        }
    }

    // 6. Placed actors and record flag 0x200.
    for k in each(b"ACHR") {
        let Some((r, _)) = read(&k)? else { continue };
        bump(&mut c, "6 ACHR\tplaced actors");
        if r.flags & 0x200 != 0 {
            bump(&mut c, "6 ACHR\trecord flag 0x200 set");
            let _ = writeln!(names, "ACHR-0x200\t{}\t{}", bind::record_key(&k), edid(&r));
        }
    }

    // 7. The player's base and its race: the resistance actor values.
    if let Some(pb) = a.get(3) {
        let found = store
            .winners()
            .filter(|w| !w.deleted && w.signature == *b"NPC_")
            .map(|w| store.overrides().form_key(w.key, store.order()))
            .find(|k| {
                store
                    .raw(k, &Budget::new(max))
                    .ok()
                    .flatten()
                    .and_then(|r| bind::editor_id(&r))
                    .is_some_and(|e| e == *pb)
            });
        if let Some(k) = found {
            let (r, p) = read(&k)?.ok_or("the player's base could not be read")?;
            let race = stats::ActorLevel::decode(&r, store.order(), p)
                .ok()
                .flatten()
                .and_then(|l| l.race);
            let mut lists = vec![("the base", r, p)];
            if let Some(race) = race {
                if let Some((rr, rp)) = read(&race)? {
                    lists.push(("its race", rr, rp));
                }
            }
            for (who, rec, pl) in lists {
                if let Ok(Some(list)) =
                    stats::properties(&rec, store.order(), pl, &Budget::new(max))
                {
                    for x in list {
                        if x.actor_value.as_ref().is_some_and(|v| resists.contains(v)) {
                            bump(
                                &mut c,
                                format!(
                                    "7 the player's base\t{who} lists a resistance actor value\t{}",
                                    band(x.value as i64)
                                ),
                            );
                        }
                    }
                }
            }
        }
    }

    let mut out = String::from(
        "# damage_census: what the records store about damage (spec/damage.md); counts and values only, no record named\n",
    );
    if a.len() > 3 && !c.keys().any(|k| k.starts_with("7 ")) {
        bump(
            &mut c,
            "7 the player's base\tneither it nor its race lists a resistance actor value",
        );
    }
    for (k, v) in &c {
        let _ = writeln!(out, "{k}\t{v}");
    }
    std::fs::write(&a[1], out)?;
    std::fs::write(&a[2], names)?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
