#![forbid(unsafe_code)]
//! Census of what the records store about effects (`spec/effects.md`):
//! magic effects (MGEF `DATA`: size, archetype, actor value, flags,
//! resistance, scripts, own conditions), the effect lists of spells,
//! enchantments and ingestibles (`EFID`, `EFIT` bands, conditions), the
//! ingestibles' `ENIT` (flags, addiction spell and chance), the spells
//! actor bases and races list (`SPLO`), the condition functions whose
//! first or second parameter names a magic effect, spell, enchantment or
//! ingestible, and the game settings whose editor ID holds a word of
//! radiation, addiction or hunger. OUT.txt holds counts, codes and bands
//! only (committed as `spec/magic-effect-census.txt`); NAMES.txt (never
//! committed) the editor IDs behind them.
//!
//! ```text
//! magic_effect_census MANIFEST OUT.txt NAMES.txt [ROLE PLUGIN:OBJECTID]...
//! ```
//!
//! Each `ROLE PLUGIN:OBJECTID` pair names an actor value by a word of the
//! caller's (`health`, `rads`, ...): the counts by actor value use the word
//! for it and a rank for the others.
use fo4_core::{Budget, Manifest};
use fo4_plugin::{
    actor::Context,
    condition,
    effects::{self, flag, EffectEntry, Ingestible, MagicEffect},
    typed::Store,
    FormKey, Record,
};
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

fn fband(x: f32) -> &'static str {
    if !x.is_finite() {
        "not finite"
    } else if x < 0.0 {
        "negative"
    } else if x == 0.0 {
        "0"
    } else if x < 1.0 {
        "above 0, below 1"
    } else if x == 1.0 {
        "1"
    } else if x < 10.0 {
        "above 1, below 10"
    } else if x < 100.0 {
        "10 to below 100"
    } else if x < 1000.0 {
        "100 to below 1000"
    } else {
        "1000 or more"
    }
}

fn uband(n: u32) -> &'static str {
    match n {
        0 => "0",
        1..=9 => "1-9",
        10..=59 => "10-59",
        60..=599 => "60-599",
        600..=3599 => "600-3599",
        3600..=86399 => "3600-86399",
        _ => "86400 or more",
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
    if a.len() < 3 || a.len().is_multiple_of(2) {
        return Err(
            "magic_effect_census MANIFEST OUT.txt NAMES.txt [ROLE PLUGIN:OBJECTID]...".into(),
        );
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let mut roles: BTreeMap<String, String> = BTreeMap::new();
    for p in a[3..].chunks(2) {
        let k =
            fo4_vm::player::parse_key(&p[1]).ok_or("a role's actor value as PLUGIN:OBJECTID")?;
        roles.insert(bind::record_key(&k), p[0].clone());
    }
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

    // 1. Magic effects.
    let mut mgef: BTreeMap<String, MagicEffect> = BTreeMap::new();
    let mut av_effects: BTreeMap<String, u64> = BTreeMap::new();
    let mut av_names: BTreeMap<String, String> = BTreeMap::new();
    for k in each(b"MGEF") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "1 MGEF\trecords");
        let e = match MagicEffect::decode(&r, store.order(), p, &Budget::new(max)) {
            Ok(e) => e,
            Err(e) => {
                bump(&mut c, format!("1 MGEF\tnot read\t{}", e.code));
                continue;
            }
        };
        let ar = e.archetype;
        bump(&mut c, format!("1 MGEF\tarchetype\t{ar}"));
        let avt = target(&store, &e.actor_value);
        bump(
            &mut c,
            format!("1 MGEF\tarchetype and the actor value word\t{ar}\t{avt}"),
        );
        if e.actor_value.is_some() && avt == "no winning record" {
            bump(
                &mut c,
                format!(
                    "1 MGEF\tactor value word naming no record, as a number\t{}",
                    if e.actor_value_raw < 0x100 {
                        "below 0x100"
                    } else {
                        "0x100 or more"
                    }
                ),
            );
        }
        if avt == "AVIF" {
            let ak = bind::record_key(e.actor_value.as_ref().expect("AVIF"));
            *av_effects.entry(ak.clone()).or_default() += 1;
            if let std::collections::btree_map::Entry::Vacant(v) = av_names.entry(ak) {
                if let Some((ar, _)) = read(e.actor_value.as_ref().expect("AVIF"))? {
                    v.insert(edid(&ar));
                }
            }
        }
        bump(
            &mut c,
            format!(
                "1 MGEF\tresistance actor value\t{}",
                target(&store, &e.resist)
            ),
        );
        for bit in 0..32 {
            if e.flags & (1 << bit) != 0 {
                bump(
                    &mut c,
                    format!("1 MGEF\tflag bits set\t{:#010x}", 1u32 << bit),
                );
                if ar == effects::VALUE_MODIFIER {
                    bump(
                        &mut c,
                        format!("1 MGEF\tflag bits set, archetype 0\t{:#010x}", 1u32 << bit),
                    );
                }
            }
        }
        if ar == effects::VALUE_MODIFIER {
            bump(
                &mut c,
                format!(
                    "1 MGEF\tarchetype 0: bits 0x2 (recover) and 0x4 (detrimental) of fopdoc's FNV page\t{}{}",
                    if e.has(flag::RECOVER) { "0x2 set" } else { "0x2 clear" },
                    if e.has(flag::DETRIMENTAL) { ", 0x4 set" } else { ", 0x4 clear" }
                ),
            );
        }
        if e.scripted {
            bump(&mut c, format!("1 MGEF\twith a VMAD, by archetype\t{ar}"));
        }
        if e.conditions.is_some() {
            bump(
                &mut c,
                format!("1 MGEF\twith conditions after DNAM, by archetype\t{ar}"),
            );
            let n = effects::conditions_at(&r, e.conditions, &Budget::new(max))?.len();
            for _ in 0..n {
                bump(&mut c, "1 MGEF\tconditions after DNAM");
            }
        }
        let _ = writeln!(
            names,
            "MGEF {}\t{}\tarchetype {ar}\tflags {:#010x}\tactor value {}",
            bind::record_key(&k),
            edid(&r),
            e.flags,
            e.actor_value
                .as_ref()
                .map(|x| av_names
                    .get(&bind::record_key(x))
                    .cloned()
                    .unwrap_or_else(|| bind::record_key(x)))
                .unwrap_or_else(|| "-".into())
        );
        mgef.insert(bind::record_key(&k), e);
    }
    // Actor values by the magic effects naming them: the caller's words,
    // the others by rank.
    let mut ranked: Vec<(&String, &u64)> = av_effects.iter().collect();
    ranked.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
    bump(&mut c, "1 MGEF\tdistinct actor values named");
    *c.get_mut("1 MGEF\tdistinct actor values named")
        .expect("set") = ranked.len() as u64;
    for (i, (k, n)) in ranked.iter().enumerate() {
        let label = match roles.get(*k) {
            Some(r) => format!("the caller's {r}"),
            None => format!("rank {}", i + 1),
        };
        *c.entry(format!("1 MGEF\tmagic effects by actor value\t{label}"))
            .or_default() += **n;
        let _ = writeln!(
            names,
            "actor value {label}\t{k}\t{}\t{n} magic effects",
            av_names.get(*k).map(String::as_str).unwrap_or("-")
        );
    }

    // 2. Effect lists.
    let mut lists: BTreeMap<String, (Vec<EffectEntry>, usize)> = BTreeMap::new();
    let mut addiction_spells: BTreeSet<String> = BTreeSet::new();
    for s in effects::EFFECT_HOLDERS {
        let t = sig(s);
        for k in each(s) {
            let Some((r, p)) = read(&k)? else { continue };
            bump(&mut c, format!("2 {t}\trecords"));
            let list = match effects::effect_list(&r, store.order(), p) {
                Ok(l) => l,
                Err(e) => {
                    bump(&mut c, format!("2 {t}\teffect list not read\t{}", e.code));
                    continue;
                }
            };
            bump(
                &mut c,
                format!("2 {t}\teffects in the list\t{}", list.len().min(10)),
            );
            for e in &list {
                let ek = e.effect.as_ref().map(bind::record_key);
                let me = ek.as_ref().and_then(|x| mgef.get(x));
                bump(
                    &mut c,
                    format!("2 {t}\tEFID names\t{}", target(&store, &e.effect)),
                );
                bump(
                    &mut c,
                    format!("2 {t}\tEFIT magnitude (f32 at 0)\t{}", fband(e.magnitude)),
                );
                bump(
                    &mut c,
                    format!("2 {t}\tEFIT area (u32 at 4)\t{}", uband(e.area)),
                );
                bump(
                    &mut c,
                    format!("2 {t}\tEFIT duration (u32 at 8)\t{}", uband(e.duration)),
                );
                if e.conditions.is_some() {
                    bump(&mut c, format!("2 {t}\tentries with conditions after EFIT"));
                }
                let Some(me) = me else { continue };
                bump(
                    &mut c,
                    format!("2 {t}\tentries by archetype\t{}", me.archetype),
                );
                if me.archetype == effects::VALUE_MODIFIER {
                    let shape = match (me.has(flag::RECOVER), e.duration) {
                        (true, 0) => "0x2 set, duration 0",
                        (true, _) => "0x2 set, duration above 0",
                        (false, 0) => "0x2 clear, duration 0",
                        (false, _) => "0x2 clear, duration above 0",
                    };
                    bump(
                        &mut c,
                        format!("2 {t}\tarchetype 0 entries by shape\t{shape}"),
                    );
                    if let Some(av) = me.actor_value.as_ref().map(bind::record_key) {
                        if let Some(role) = roles.get(&av) {
                            bump(
                                &mut c,
                                format!(
                                    "2 {t}\tarchetype 0 entries on the caller's {role}\t{shape}"
                                ),
                            );
                        }
                    }
                }
            }
            if *s == *b"ALCH" {
                let ing = match Ingestible::decode(&r, store.order(), p) {
                    Ok(i) => i,
                    Err(e) => {
                        bump(&mut c, format!("3 ALCH\tENIT not read\t{}", e.code));
                        continue;
                    }
                };
                for bit in 0..32 {
                    if ing.flags & (1 << bit) != 0 {
                        bump(
                            &mut c,
                            format!("3 ALCH\tENIT flag bits set\t{:#010x}", 1u32 << bit),
                        );
                    }
                }
                bump(
                    &mut c,
                    format!(
                        "3 ALCH\tENIT addiction (FormID at 8) and chance (f32 at 12)\t{}\t{}",
                        target(&store, &ing.addiction),
                        fband(ing.addiction_chance)
                    ),
                );
                bump(
                    &mut c,
                    format!(
                        "3 ALCH\tENIT word at 16\t{}",
                        target(&store, &ing.consume_sound)
                    ),
                );
                if let Some(ak) = &ing.addiction {
                    addiction_spells.insert(bind::record_key(ak));
                    let _ = writeln!(
                        names,
                        "ALCH {}\t{}\taddiction {}\tchance {}",
                        bind::record_key(&k),
                        edid(&r),
                        bind::record_key(ak),
                        ing.addiction_chance
                    );
                }
            }
            if *s == *b"SPEL" {
                if let Some(sp) = r.subrecords.iter().find(|x| x.signature == *b"SPIT") {
                    bump(&mut c, format!("2 SPEL\tSPIT size\t{}", r.data(sp).len()));
                }
            }
            lists.insert(bind::record_key(&k), (list, p));
        }
    }
    add_n(
        &mut c,
        "3 ALCH\tdistinct addiction spells",
        addiction_spells.len() as u64,
    );
    for sk in &addiction_spells {
        let n = lists.get(sk).map(|x| x.0.len());
        bump(
            &mut c,
            format!(
                "3 ALCH\taddiction spells by their effects\t{}",
                n.map_or("not a winning SPEL".to_string(), |n| n.to_string())
            ),
        );
        if let Some((l, _)) = lists.get(sk) {
            for e in l {
                if let Some(me) = e
                    .effect
                    .as_ref()
                    .and_then(|x| mgef.get(&bind::record_key(x)))
                {
                    bump(
                        &mut c,
                        format!(
                            "3 ALCH\taddiction spells' entries by archetype\t{}",
                            me.archetype
                        ),
                    );
                }
            }
        }
    }

    // 4. Spells listed by actor bases and races.
    for s in [b"NPC_", b"RACE"] {
        let t = sig(s);
        for k in each(s) {
            let Some((r, p)) = read(&k)? else { continue };
            let l = match effects::spell_list(&r, store.order(), p) {
                Ok(l) => l,
                Err(e) => {
                    bump(&mut c, format!("4 {t}\tSPLO not read\t{}", e.code));
                    continue;
                }
            };
            if l.is_empty() {
                continue;
            }
            bump(&mut c, format!("4 {t}\trecords with SPLO"));
            for sk in &l {
                bump(
                    &mut c,
                    format!("4 {t}\tSPLO names\t{}", target(&store, &Some(sk.clone()))),
                );
            }
        }
    }

    // 5. Condition functions whose parameter names an effect record.
    let wanted = [b"MGEF", b"SPEL", b"ENCH", b"ALCH"];
    let mut hosts = 0u64;
    for w in store.winners().filter(|w| !w.deleted) {
        let k = store.overrides().form_key(w.key, store.order());
        let Some((r, p)) = read(&k)? else { continue };
        if !r.subrecords.iter().any(|s| s.signature == *b"CTDA") {
            continue;
        }
        hosts += 1;
        let Ok(ls) = condition::lists(&r, &Budget::new(max)) else {
            continue;
        };
        let ctx = Context {
            order: store.order(),
            plugin: p,
        };
        for l in ls {
            for cd in l.conditions {
                for (which, raw) in [
                    ("parameter 1", cd.ctda.param1),
                    ("parameter 2", cd.ctda.param2),
                ] {
                    let Ok(Some(f)) = condition::form(ctx, raw, &r.source.file, 0) else {
                        continue;
                    };
                    let Some(s) = store.signature(&f) else {
                        continue;
                    };
                    if !wanted.contains(&&s) {
                        continue;
                    }
                    bump(
                        &mut c,
                        format!(
                            "5 conditions by function whose {which} names\t{}\t{}",
                            cd.ctda.function,
                            sig(&s)
                        ),
                    );
                    bump(
                        &mut c,
                        format!(
                            "5 conditions by function and host record type\t{}\t{}",
                            cd.ctda.function,
                            sig(&r.signature)
                        ),
                    );
                }
            }
        }
    }
    add_n(&mut c, "5 records with conditions read", hosts);

    // 6. Game settings by a word of their editor ID.
    for k in each(b"GMST") {
        let Some((r, _)) = read(&k)? else { continue };
        let id = edid(&r);
        let low = id.to_ascii_lowercase();
        for word in ["rad", "addict", "hunger", "thirst", "withdraw"] {
            if low.contains(word) {
                bump(&mut c, format!("6 GMST\teditor IDs holding\t{word}"));
                let _ = writeln!(
                    names,
                    "GMST {id}\t{word}\tf32 {:?}",
                    fo4_plugin::stats::setting_f32(&r)
                );
            }
        }
    }

    let mut out = String::from(
        "# magic_effect_census: counts, codes and bands only (spec/effects.md). Archetypes and condition functions are bare numbers; actor values are the caller's role words or ranks.\n",
    );
    for (k, v) in &c {
        let _ = writeln!(out, "{v}\t{k}");
    }
    std::fs::write(&a[1], out)?;
    std::fs::write(&a[2], names)?;
    Ok(())
}

fn add_n(m: &mut Counts, k: &str, n: u64) {
    *m.entry(k.to_string()).or_default() += n;
}

fn main() {
    if let Err(e) = run() {
        eprintln!("magic_effect_census: {e}");
        std::process::exit(1);
    }
}
