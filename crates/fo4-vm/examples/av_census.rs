#![forbid(unsafe_code)]
//! Census of what the records store about actor values and levels
//! (`spec/actor-values.md`): the actor-value records (AVIF NAM0, AVFL,
//! NAM1), the property lists (PRPS) of races and actor bases, and the level
//! words of actor bases' ACBS, over every winning record. OUT.txt holds
//! counts and values only (committed as `spec/actor-values-census.txt`);
//! NAMES.txt (never committed) the editor IDs behind them and the game
//! settings whose editor ID contains one of the caller's words.
//!
//! ```text
//! av_census MANIFEST OUT.txt [NAMES.txt [WORD...]]
//! ```
use fo4_core::{Budget, Manifest};
use fo4_plugin::{
    stats::{self, ActorLevel, ActorValueInfo},
    typed::Store,
    FormKey,
};
use fo4_vm::bind;
use std::{collections::BTreeMap, fmt::Write as _, path::Path};

type E = Box<dyn std::error::Error>;
type Counts = BTreeMap<String, u64>;
fn bump(m: &mut Counts, k: impl Into<String>) {
    *m.entry(k.into()).or_default() += 1;
}

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        return Err("av_census MANIFEST OUT.txt [NAMES.txt [WORD...]]".into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let mut c = Counts::new();
    let mut names = String::new();
    let edid = |k: &FormKey| -> String {
        store
            .raw(k, &Budget::new(max))
            .ok()
            .flatten()
            .and_then(|r| bind::editor_id(&r))
            .unwrap_or_else(|| "-".into())
    };
    // Actor-value records.
    let mut defaults: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for w in store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"AVIF")
    {
        let k = store.overrides().form_key(w.key, store.order());
        let Some(r) = store.raw(&k, &Budget::new(max))? else {
            continue;
        };
        bump(&mut c, "AVIF\trecords");
        match ActorValueInfo::decode(&r) {
            Ok(i) => {
                let d = i.default.map_or("none".into(), |v| format!("{v}"));
                bump(&mut c, format!("AVIF\tNAM0 value\t{d}"));
                bump(
                    &mut c,
                    format!(
                        "AVIF\tNAM1 value\t{}",
                        i.kind.map_or("none".into(), |v| v.to_string())
                    ),
                );
                bump(
                    &mut c,
                    format!(
                        "AVIF\tAVFL\t{}",
                        if i.flags.is_some() {
                            "present"
                        } else {
                            "absent"
                        }
                    ),
                );
                defaults.entry(d).or_default().push(edid(&k));
            }
            Err(e) => bump(&mut c, format!("AVIF\tnot read\t{}", e.code)),
        }
    }
    for (d, v) in &defaults {
        if d != "0" {
            let _ = writeln!(names, "AVIF NAM0 {d}: {}", v.join(" "));
        }
    }
    // Property lists of races and actor bases.
    let mut player_like: Vec<String> = Vec::new();
    for sig in [b"RACE", b"NPC_"] {
        let t = String::from_utf8_lossy(sig).into_owned();
        for w in store
            .winners()
            .filter(|w| !w.deleted && w.signature == *sig)
        {
            let k = store.overrides().form_key(w.key, store.order());
            let Some((r, plugin)) = store.raw_with_plugin(&k, &Budget::new(max))? else {
                continue;
            };
            bump(&mut c, format!("{t}\trecords"));
            match stats::properties(&r, store.order(), plugin, &Budget::new(max)) {
                Ok(None) => bump(&mut c, format!("{t}\tPRPS\tabsent")),
                Ok(Some(ps)) => {
                    bump(&mut c, format!("{t}\tPRPS\tread"));
                    let mut seen = std::collections::BTreeSet::new();
                    for p in &ps {
                        bump(&mut c, format!("{t}\tPRPS pairs"));
                        let what = match &p.actor_value {
                            Some(av) => match store.signature(av) {
                                Some(s) if s == *b"AVIF" => "a winning AVIF",
                                Some(_) => "another record type",
                                None if p.raw & 0x00ff_ffff < 0x800 => {
                                    "a number below 0x800 that names no record"
                                }
                                None => "no winning record",
                            },
                            None => "zero",
                        };
                        bump(&mut c, format!("{t}\tPRPS actor value word\t{what}"));
                        if !seen.insert(p.raw) {
                            bump(
                                &mut c,
                                format!("{t}\tPRPS actor value repeated in one list"),
                            );
                        }
                        if p.value.fract() != 0.0 {
                            bump(&mut c, format!("{t}\tPRPS value not an integer"));
                        }
                        if p.value < 0.0 {
                            bump(&mut c, format!("{t}\tPRPS value negative"));
                        }
                    }
                }
                Err(e) => bump(&mut c, format!("{t}\tPRPS not read\t{}", e.code)),
            }
            if sig != b"NPC_" {
                continue;
            }
            match ActorLevel::decode(&r, store.order(), plugin) {
                Ok(None) => bump(&mut c, "NPC_\tACBS\tabsent"),
                Ok(Some(l)) => {
                    let templ = if l.template.is_some() {
                        "with TPLT"
                    } else {
                        "without TPLT"
                    };
                    let rel = if l.relative() {
                        "bit 7 set"
                    } else {
                        "bit 7 clear"
                    };
                    bump(&mut c, format!("NPC_\tACBS\t{rel}\t{templ}"));
                    let band = |v: u16| -> String {
                        match v {
                            0 => "0".into(),
                            1..=100 => format!("{v}"),
                            _ if v.is_multiple_of(1000) => "a multiple of 1000 above 100".into(),
                            _ if v.is_multiple_of(250) => "a multiple of 250 above 100".into(),
                            _ if v.is_multiple_of(10) => "another multiple of 10 above 100".into(),
                            _ => "another value above 100".into(),
                        }
                    };
                    bump(
                        &mut c,
                        format!("NPC_\tACBS u16 at 6, {rel}\t{}", band(l.level)),
                    );
                    if l.relative() {
                        bump(
                            &mut c,
                            format!("NPC_\tACBS u16 at 6, {rel}, exact\t{}", l.level),
                        );
                        bump(
                            &mut c,
                            format!("NPC_\tACBS u16 at 8, {rel}\t{}", band(l.calc_min)),
                        );
                        bump(
                            &mut c,
                            format!("NPC_\tACBS u16 at 10, {rel}\t{}", band(l.calc_max)),
                        );
                        if l.calc_max != 0 && l.calc_max < l.calc_min {
                            bump(
                                &mut c,
                                format!("NPC_\tACBS u16 at 10 below u16 at 8, {rel}"),
                            );
                        }
                    } else {
                        if l.calc_min != 0 || l.calc_max != 0 {
                            bump(&mut c, format!("NPC_\tACBS u16 at 8 or 10 not zero, {rel}"));
                        }
                        if l.level == 1 && l.template.is_none() && l.race.is_some() {
                            player_like.push(edid(&k));
                        }
                    }
                }
                Err(e) => bump(&mut c, format!("NPC_\tACBS not read\t{}", e.code)),
            }
        }
    }
    let _ = writeln!(
        names,
        "NPC_ untemplated, level word 1, bit 7 clear: {}",
        player_like.len()
    );
    // Game settings named by the caller's words (names file only).
    if a.len() > 3 {
        let words: Vec<String> = a[3..].iter().map(|w| w.to_ascii_lowercase()).collect();
        for w in store
            .winners()
            .filter(|w| !w.deleted && w.signature == *b"GMST")
        {
            let k = store.overrides().form_key(w.key, store.order());
            let Some(r) = store.raw(&k, &Budget::new(max))? else {
                continue;
            };
            let e = bind::editor_id(&r).unwrap_or_default();
            let low = e.to_ascii_lowercase();
            if words.iter().any(|x| low.contains(x.as_str())) {
                let v = stats::setting_f32(&r).map_or("not four bytes".into(), |v| {
                    format!("f32 {v} u32 {}", v.to_bits())
                });
                let _ = writeln!(names, "GMST {e} {v}");
            }
        }
    }
    let mut out = String::from(
        "# av_census: counts and values only (spec/actor-values.md). Winning records, deleted left out.\n",
    );
    for (k, n) in &c {
        let _ = writeln!(out, "{n}\t{k}");
    }
    std::fs::write(&a[1], out)?;
    if let Some(p) = a.get(2) {
        std::fs::write(p, names)?;
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("av_census: {e}");
        std::process::exit(1);
    }
}
