#![forbid(unsafe_code)]
//! Census of what the perk records store (`spec/perks.md`): the perks
//! (`DATA` fields, own conditions and the functions they ask, `NNAM`
//! chains), their entries by type (quest stage, ability, entry point), the
//! abilities' spells and the actor values their entries name, and every
//! entry point by how many perks use it, its function codes, `EPFT` data
//! types and `EPFD` sizes, condition tabs and their run-on words, what an
//! `EPFD` word names, and the model of `fo4-vm` it touches: decided by the
//! data where the data decides it (a leveled list, a spell, an actor
//! value), else by the role the caller names for its index. Actor bases'
//! `PRKR` lists close it. OUT.txt holds counts, codes and bands only
//! (committed as `spec/perk-census.txt`); NAMES.txt (never committed) the
//! editor IDs behind them.
//!
//! ```text
//! perk_census MANIFEST OUT.txt NAMES.txt [--av ROLE PLUGIN:OBJECTID]... [--point ROLE N]...
//! ```
//!
//! `--av` names an actor value by a word of the caller's (as
//! `--actor-value-role` does for the store); `--point` names entry point
//! `N` by one of the roles of [`fo4_vm::perks::ROLES`]. Both are caller
//! assumptions: neither is read from a public source, and the census says
//! which lines rest on them.
use fo4_core::{Budget, Manifest};
use fo4_plugin::{
    effects::{self as fx, MagicEffect},
    perks::{self, data_type, kind, Body, Perk},
    typed::Store,
    FormKey, Record,
};
use fo4_vm::{bind, perks::Role};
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
fn add(m: &mut Counts, k: impl Into<String>, n: u64) {
    *m.entry(k.into()).or_default() += n;
}

fn sig(s: &[u8; 4]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

fn fband(x: f32) -> &'static str {
    if !x.is_finite() {
        "not finite"
    } else if x < -1.0 {
        "below -1"
    } else if x == -1.0 {
        "-1"
    } else if x < 0.0 {
        "above -1, below 0"
    } else if x == 0.0 {
        "0"
    } else if x < 1.0 {
        "above 0, below 1"
    } else if x == 1.0 {
        "1"
    } else if x < 2.0 {
        "above 1, below 2"
    } else if x < 10.0 {
        "2 to below 10"
    } else if x < 100.0 {
        "10 to below 100"
    } else {
        "100 or more"
    }
}

fn level_band(n: u8) -> &'static str {
    match n {
        0 => "0",
        1..=9 => "1-9",
        10..=19 => "10-19",
        20..=29 => "20-29",
        30..=49 => "30-49",
        _ => "50 or more",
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
    let usage =
        "perk_census MANIFEST OUT.txt NAMES.txt [--av ROLE PLUGIN:OBJECTID]... [--point ROLE N]...";
    if a.len() < 3 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let mut av_roles: BTreeMap<String, String> = BTreeMap::new();
    let mut point_roles: BTreeMap<u8, Role> = BTreeMap::new();
    let mut i = 3;
    while i < a.len() {
        match a[i].as_str() {
            "--av" if i + 2 < a.len() => {
                let k = fo4_vm::player::parse_key(&a[i + 2]).ok_or(usage)?;
                av_roles.insert(bind::record_key(&k), a[i + 1].clone());
                i += 3;
            }
            "--point" if i + 2 < a.len() => {
                let r = Role::parse(&a[i + 1]).ok_or("--point ROLE N: an unknown role")?;
                let n: u8 = a[i + 2].parse().map_err(|_| usage)?;
                point_roles.insert(n, r);
                i += 3;
            }
            _ => return Err(usage.into()),
        }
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
    let av_word = |k: &str, ranks: &BTreeMap<String, usize>| -> String {
        match av_roles.get(k) {
            Some(r) => format!("the caller's {r}"),
            None => match ranks.get(k) {
                Some(n) => format!("another actor value (rank {n})"),
                None => "another actor value".into(),
            },
        }
    };

    // 1. Perks.
    let mut perks_read: BTreeMap<String, (Perk, Record, usize)> = BTreeMap::new();
    for k in each(b"PERK") {
        let Some((r, p)) = read(&k)? else { continue };
        bump(&mut c, "1 PERK\trecords");
        match Perk::decode(&r, store.order(), p) {
            Ok(x) => {
                perks_read.insert(bind::record_key(&k), (x, r, p));
            }
            Err(e) => bump(&mut c, format!("1 PERK\tnot read\t{}", e.code)),
        }
    }
    let mut next_of: BTreeMap<String, String> = BTreeMap::new();
    for (k, (x, r, p)) in &perks_read {
        let d = x.data;
        bump(&mut c, format!("1 PERK\tDATA byte 0 (trait)\t{}", d.trait_));
        bump(
            &mut c,
            format!(
                "1 PERK\tDATA byte 1 (minimum level)\t{}",
                level_band(d.level)
            ),
        );
        bump(&mut c, format!("1 PERK\tDATA byte 2 (ranks)\t{}", d.ranks));
        bump(
            &mut c,
            format!("1 PERK\tDATA byte 3 (playable)\t{}", d.playable),
        );
        bump(
            &mut c,
            format!("1 PERK\tDATA byte 4 (hidden)\t{}", d.hidden),
        );
        bump(
            &mut c,
            format!(
                "1 PERK\tentries\t{}",
                if x.entries.len() >= 5 {
                    "5 or more".to_string()
                } else {
                    x.entries.len().to_string()
                }
            ),
        );
        if x.scripted {
            bump(&mut c, "1 PERK\twith a VMAD");
        }
        if let Some(n) = &x.next {
            bump(
                &mut c,
                format!("1 PERK\tNNAM names\t{}", target(&store, &Some(n.clone()))),
            );
            next_of.insert(k.clone(), bind::record_key(n));
        }
        let own = perks::conditions_at(r, x.conditions, &Budget::new(max))?;
        if !own.is_empty() {
            bump(&mut c, "1 PERK\twith own conditions");
            let fns: BTreeSet<u16> = own.iter().map(|q| q.ctda.function).collect();
            for f in &fns {
                bump(
                    &mut c,
                    format!("1 PERK\tperks whose own conditions ask function\t{f}"),
                );
            }
            for q in &own {
                bump(
                    &mut c,
                    format!("1 PERK\town conditions by function\t{}", q.ctda.function),
                );
                if q.ctda.function == 14 || q.ctda.function == 277 {
                    let avk = fo4_plugin::condition::form(
                        fo4_plugin::actor::Context {
                            order: store.order(),
                            plugin: *p,
                        },
                        q.ctda.param1,
                        &r.source.file,
                        0,
                    )
                    .ok()
                    .flatten();
                    let w = avk
                        .as_ref()
                        .map(|k| av_word(&bind::record_key(k), &BTreeMap::new()))
                        .unwrap_or_else(|| "a word naming no record".into());
                    bump(
                        &mut c,
                        format!(
                            "1 PERK\tfunction {}'s actor value in own conditions\t{w}",
                            q.ctda.function
                        ),
                    );
                }
            }
        }
        let _ = writeln!(
            names,
            "PERK {k}\t{}\tlevel {}\tranks {}\tplayable {}\thidden {}\tentries {}",
            edid(r),
            d.level,
            d.ranks,
            d.playable,
            d.hidden,
            x.entries.len()
        );
    }
    // NNAM chains: the perks no other perk names first.
    let named: BTreeSet<&String> = next_of.values().collect();
    for k in perks_read.keys().filter(|k| !named.contains(k)) {
        let mut n = 1;
        let mut seen = BTreeSet::from([k.clone()]);
        let mut at = k.clone();
        let mut cycle = false;
        while let Some(nx) = next_of.get(&at) {
            if !seen.insert(nx.clone()) {
                cycle = true;
                break;
            }
            n += 1;
            at = nx.clone();
        }
        bump(
            &mut c,
            format!(
                "1 PERK\tNNAM chains by length (from a perk no NNAM names){}\t{n}",
                if cycle { ", back to a perk seen" } else { "" }
            ),
        );
    }
    let in_cycle = perks_read.keys().filter(|k| named.contains(k)).count()
        - perks_read
            .keys()
            .filter(|k| !named.contains(k))
            .map(|k| {
                let mut n = 0;
                let mut at = k.clone();
                let mut seen = BTreeSet::from([k.clone()]);
                while let Some(nx) = next_of.get(&at) {
                    if !seen.insert(nx.clone()) {
                        break;
                    }
                    n += 1;
                    at = nx.clone();
                }
                n
            })
            .sum::<usize>();
    add(
        &mut c,
        "1 PERK\tperks named by an NNAM only in a ring",
        in_cycle as u64,
    );

    // 2. Entries by type.
    let mut mgef: BTreeMap<String, Option<MagicEffect>> = BTreeMap::new();
    let mut ability_avs: BTreeMap<String, u64> = BTreeMap::new();
    struct Point {
        perks: BTreeSet<String>,
        entries: u64,
    }
    let mut points: BTreeMap<u8, Point> = BTreeMap::new();
    let mut point_lines = Counts::new();
    for (k, (x, r, p)) in &perks_read {
        for e in &x.entries {
            bump(
                &mut c,
                format!("2 entries\tby type (PRKE byte 0)\t{}", e.kind),
            );
            bump(&mut c, format!("2 entries\tPRKE byte 1 (rank)\t{}", e.rank));
            bump(
                &mut c,
                format!(
                    "2 entries\tPRKE byte 2 (priority)\t{}",
                    match e.priority {
                        0 => "0",
                        1..=9 => "1-9",
                        10..=99 => "10-99",
                        _ => "100 or more",
                    }
                ),
            );
            match &e.body {
                Body::Stage { quest, stage } => {
                    bump(
                        &mut c,
                        format!("2 quest stage\tDATA names\t{}", target(&store, quest)),
                    );
                    let held = quest.as_ref().and_then(|q| {
                        let (qr, qp) = read(q).ok()??;
                        let qi = fo4_plugin::quest::Quest::read(
                            &qr,
                            fo4_plugin::actor::Context {
                                order: store.order(),
                                plugin: qp,
                            },
                            &Budget::new(max),
                        )
                        .ok()?;
                        Some(qi.stages.iter().any(|s| s.stage == *stage))
                    });
                    bump(
                        &mut c,
                        format!(
                            "2 quest stage\tthe uint16 at 4 is a stage the quest holds\t{}",
                            match held {
                                Some(true) => "yes",
                                Some(false) => "no",
                                None => "quest not read",
                            }
                        ),
                    );
                    if !e.tabs.is_empty() {
                        bump(&mut c, "2 quest stage\twith condition tabs");
                    }
                }
                Body::Ability(s) => {
                    bump(
                        &mut c,
                        format!("2 ability\tDATA names\t{}", target(&store, s)),
                    );
                    let Some(s) = s else { continue };
                    let Some((sr, sp)) = read(s)? else { continue };
                    if sr.signature != *b"SPEL" {
                        continue;
                    }
                    let list = match fx::effect_list(&sr, store.order(), sp) {
                        Ok(l) => l,
                        Err(_) => {
                            bump(&mut c, "2 ability\tspell's effect list not read");
                            continue;
                        }
                    };
                    bump(
                        &mut c,
                        format!("2 ability\tspell entries\t{}", list.len().min(5)),
                    );
                    for fe in &list {
                        if fe.conditions.is_some() {
                            bump(&mut c, "2 ability\tspell entries with conditions");
                        }
                        bump(
                            &mut c,
                            format!(
                                "2 ability\tspell entries by duration\t{}",
                                if fe.duration == 0 { "0" } else { "above 0" }
                            ),
                        );
                        let Some(ek) = &fe.effect else { continue };
                        let kk = bind::record_key(ek);
                        let me = mgef
                            .entry(kk)
                            .or_insert_with(|| {
                                let (mr, mp) = read(ek).ok()??;
                                MagicEffect::decode(&mr, store.order(), mp, &Budget::new(max)).ok()
                            })
                            .clone();
                        let Some(me) = me else {
                            bump(
                                &mut c,
                                "2 ability\tspell entries whose magic effect is not read",
                            );
                            continue;
                        };
                        bump(
                            &mut c,
                            format!("2 ability\tspell entries by archetype\t{}", me.archetype),
                        );
                        if me.conditions.is_some() {
                            bump(
                                &mut c,
                                "2 ability\tspell entries whose magic effect has conditions",
                            );
                        }
                        if me.archetype == fx::VALUE_MODIFIER {
                            if let Some(av) = &me.actor_value {
                                if store.signature(av) == Some(*b"AVIF") {
                                    *ability_avs.entry(bind::record_key(av)).or_default() += 1;
                                }
                            }
                        }
                    }
                }
                Body::Point {
                    point,
                    function,
                    tabs,
                } => {
                    let pt = points.entry(*point).or_insert(Point {
                        perks: BTreeSet::new(),
                        entries: 0,
                    });
                    pt.perks.insert(k.clone());
                    pt.entries += 1;
                    let dt = e.data_type.map_or("none".to_string(), |x| x.to_string());
                    bump(
                        &mut c,
                        format!("3 entry points\tfunction codes\t{function}"),
                    );
                    bump(&mut c, format!("3 entry points\tEPFT codes\t{dt}"));
                    bump(
                        &mut c,
                        format!(
                            "3 entry points\tEPFT code and EPFD size\t{dt}\t{}",
                            e.epfd
                                .as_ref()
                                .map_or("none".to_string(), |d| d.len().to_string())
                        ),
                    );
                    bump(
                        &mut c,
                        format!("3 entry points\tfunction code and EPFT code\t{function}\t{dt}"),
                    );
                    bump(&mut c, format!("3 entry points\tDATA tab count\t{tabs}"));
                    bump(
                        &mut c,
                        format!(
                            "3 entry points\tPRKC tabs present against DATA's tab count\t{}",
                            if e.tabs.len() <= *tabs as usize {
                                "at most the count"
                            } else {
                                "more than the count"
                            }
                        ),
                    );
                    for t in &e.tabs {
                        bump(&mut c, format!("3 entry points\tPRKC run-on\t{}", t.run_on));
                        let cs = perks::conditions_at(r, Some(t.first), &Budget::new(max))?;
                        for q in cs {
                            bump(
                                &mut c,
                                format!(
                                    "3 entry points\ttab conditions by run-on and function\t{}\t{}",
                                    t.run_on, q.ctda.function
                                ),
                            );
                        }
                    }
                    if e.epfb.is_some() {
                        bump(&mut c, "3 entry points\twith EPFB");
                    }
                    if e.epf2.is_some() {
                        bump(&mut c, format!("3 entry points\twith EPF2, by EPFT\t{dt}"));
                    }
                    if let Some(f3) = e.epf3 {
                        bump(&mut c, format!("3 entry points\tEPF3 words\t{f3}"));
                    }
                    let word = match e.data_type {
                        Some(data_type::FORM) | Some(data_type::FORM_FLOAT) => {
                            perks::data_form(r, e, store.order(), *p).ok().flatten()
                        }
                        _ => None,
                    };
                    let named = match e.data_type {
                        Some(data_type::FORM) | Some(data_type::FORM_FLOAT) => {
                            target(&store, &word)
                        }
                        _ => "-".into(),
                    };
                    if named != "-" {
                        bump(
                            &mut c,
                            format!(
                                "3 entry points\tEPFD's first word names, by EPFT\t{dt}\t{named}"
                            ),
                        );
                    }
                    if let Some(x) = e.float() {
                        bump(
                            &mut c,
                            format!(
                                "3 entry points\tEPFT 1 float by function\t{function}\t{}",
                                fband(x)
                            ),
                        );
                    }
                    if let Some(x) = e.second_float() {
                        bump(&mut c, format!("3 entry points\tEPFT 8 second word as a float by function\t{function}\t{}", fband(x)));
                    }
                    // Per entry point.
                    bump(&mut point_lines, format!("{point}\tfunction\t{function}"));
                    bump(&mut point_lines, format!("{point}\tEPFT\t{dt}"));
                    bump(&mut point_lines, format!("{point}\ttabs\t{tabs}"));
                    if named != "-" {
                        bump(&mut point_lines, format!("{point}\tEPFD names\t{named}"));
                    }
                    if e.data_type == Some(data_type::FORM_FLOAT) && named == "AVIF" {
                        let w = av_word(
                            &bind::record_key(word.as_ref().expect("AVIF")),
                            &BTreeMap::new(),
                        );
                        bump(&mut point_lines, format!("{point}\tEPFD actor value\t{w}"));
                    }
                    let _ = writeln!(
                        names,
                        "ENTRY POINT {point}\tfunction {function}\tEPFT {dt}\ttabs {tabs}\t{k}\t{}\t{}\trank {} priority {}\tfloat {}\ttab run-ons {:?}\tperk playable {} level {} own conditions {}",
                        edid(r),
                        word.as_ref().map(bind::record_key).unwrap_or_default(),
                        e.rank,
                        e.priority,
                        e.float().or(e.second_float()).map_or("none".to_string(), |f| f.to_string()),
                        e.tabs.iter().map(|t| t.run_on).collect::<Vec<_>>(),
                        x.data.playable,
                        x.data.level,
                        x.conditions.is_some()
                    );
                }
                Body::Unread { kind, data } => {
                    bump(
                        &mut c,
                        format!(
                            "2 entries\tDATA not read, by type and size\t{kind}\t{}",
                            data.len()
                        ),
                    );
                }
            }
        }
    }
    let mut ranked: Vec<(&String, &u64)> = ability_avs.iter().collect();
    ranked.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
    let ranks: BTreeMap<String, usize> = ranked
        .iter()
        .enumerate()
        .map(|(i, (k, _))| ((*k).clone(), i + 1))
        .collect();
    for (k, n) in &ranked {
        add(
            &mut c,
            format!(
                "2 ability\tarchetype 0 spell entries by actor value\t{}",
                av_word(k, &ranks)
            ),
            **n,
        );
    }
    let _ = kind::ABILITY;

    // 4. Entry points by index and by model.
    for (n, pt) in &points {
        let model = fo4_vm::perks::model_of_point(*n, &point_lines, &point_roles);
        let _ = model;
        add(
            &mut c,
            format!("4 by entry point\t{n:3}\tperks"),
            pt.perks.len() as u64,
        );
        add(
            &mut c,
            format!("4 by entry point\t{n:3}\tentries"),
            pt.entries,
        );
    }
    for (k, v) in &point_lines {
        let (n, rest) = k.split_once('\t').expect("tab");
        let n: u8 = n.parse().expect("index");
        add(&mut c, format!("4 by entry point\t{n:3}\t{rest}"), *v);
    }
    let mut by_model: BTreeMap<String, (u64, u64, BTreeSet<String>)> = BTreeMap::new();
    for (n, pt) in &points {
        let (model, how) = fo4_vm::perks::model_of_point(*n, &point_lines, &point_roles);
        add(
            &mut c,
            format!("4 by entry point\t{n:3}\tmodel\t{model} ({how})"),
            1,
        );
        let e = by_model.entry(format!("{model}\t{how}")).or_default();
        e.0 += 1;
        e.1 += pt.entries;
        e.2.extend(pt.perks.iter().cloned());
    }
    for (k, (np, ne, ps)) in &by_model {
        add(&mut c, format!("5 by model\t{k}\tentry points"), *np);
        add(&mut c, format!("5 by model\t{k}\tentries"), *ne);
        add(&mut c, format!("5 by model\t{k}\tperks"), ps.len() as u64);
    }
    add(&mut c, "5 by model\tentry points used", points.len() as u64);

    // 6. Actor bases' PRKR.
    for k in each(b"NPC_") {
        let Some((r, p)) = read(&k)? else { continue };
        match perks::base_perks(&r, store.order(), p) {
            Ok(v) if v.is_empty() => {}
            Ok(v) => {
                bump(&mut c, "6 NPC_\tbases listing perks");
                if r.subrecords.iter().any(|s| s.signature == *b"TPLT") {
                    bump(&mut c, "6 NPC_\tbases listing perks, templated");
                }
                for (pk, rank) in v {
                    bump(&mut c, "6 NPC_\tPRKR entries");
                    bump(&mut c, format!("6 NPC_\tPRKR rank byte\t{rank}"));
                    bump(
                        &mut c,
                        format!("6 NPC_\tPRKR names\t{}", target(&store, &Some(pk.clone()))),
                    );
                    if perks_read
                        .get(&bind::record_key(&pk))
                        .is_some_and(|(x, _, _)| x.entries.iter().any(|e| e.kind == kind::ABILITY))
                    {
                        bump(&mut c, "6 NPC_\tPRKR naming a perk with an ability");
                    }
                }
            }
            Err(e) => bump(&mut c, format!("6 NPC_\tPRKR not read\t{}", e.code)),
        }
    }

    let mut out = String::from(
        "# perk_census: counts, codes and bands of the winning PERK records (spec/perks.md).\n\
         # Lines marked \"the caller's\" rest on the caller's naming (--av, --point), not on a public source.\n",
    );
    for (k, v) in &point_roles {
        let _ = writeln!(out, "# the caller names entry point {k}: {}", v.word());
    }
    for (k, v) in &c {
        let _ = writeln!(out, "{v}\t{k}");
    }
    std::fs::write(&a[1], out)?;
    std::fs::write(&a[2], names)?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
