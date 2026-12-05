//! The perk step over synthetic plugins (no game data): the PERK reader of
//! `fo4_plugin::perks`, the model's held perks, entry points under each
//! switch, abilities through the effect model, requirements, the natives,
//! and a headless example: a synthetic player gains two synthetic perks,
//! one through an ability and one through a damage entry point, and the
//! numbers before and after are printed with the rules each relied on.
//!
//! The entry point indexes here (201 to 206) are made up for the test.
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder, Role, Used},
    cond::{Truth, Why},
    damage::{self, Kind},
    effects,
    invstore::Inventories,
    perks::{self, Role as Point, Switches},
    quest::QuestHost,
    rules, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{
    condition::Condition,
    perks::{self as rec, kind, Body},
    typed::Store,
};

const MAX: u64 = 1 << 24;
const HP: u32 = 0x900;
const AP: u32 = 0x901;
const CW: u32 = 0x902;
const STR: u32 = 0x903;
const END: u32 = 0x904;
const AGI: u32 = 0x905;
const DR: u32 = 0x906;
const XP: u32 = 0x907;
const INT: u32 = 0x908;
const RACE: u32 = 0x911;
/// The player's base: level 2, Strength 3.
const PB: u32 = 0x920;
/// An actor's base listing P_UNNAMED.
const NPC: u32 = 0x921;
/// A base with a template.
const NPCT: u32 = 0x922;
/// A plain actor base.
const NPCP: u32 = 0x923;
/// Strength, flag 0x2, archetype 0.
const M_STR: u32 = 0x930;
/// Damage resistance, archetype 34.
const M_DR: u32 = 0x931;
const AB: u32 = 0x940;
const CHEM: u32 = 0x941;
/// An ability perk: Strength +2, damage resistance +25 (archetype 34).
const P_AB: u32 = 0x950;
/// Damage dealt x1.5, a tab run on 0: function 14, Strength >= 3.
const P_DMG: u32 = 0x951;
/// Damage dealt +2, priority 1.
const P_ADD: u32 = 0x952;
/// XP x1.5.
const P_XP: u32 = 0x953;
/// Damage taken x (1 + Strength x 0.1).
const P_AV: u32 = 0x954;
/// Damage dealt x2 for rank 1 only.
const P_RANK: u32 = 0x955;
/// An entry on an index no caller names.
const P_UNNAMED: u32 = 0x956;
/// Level 5, own condition function 277 Intelligence >= 3, NNAM P_REQ2.
const P_REQ: u32 = 0x957;
const P_REQ2: u32 = 0x958;
/// Magnitude x2 and duration +5.
const P_MAG: u32 = 0x959;
/// A tab run on 1.
const P_RUN1: u32 = 0x95a;
const CELL: u32 = 0x9a0;
const A1: u32 = 0x9b0;
const A2: u32 = 0x9b1;
const A3: u32 = 0x9b2;

const DEALT: u8 = 201;
const TAKEN: u8 = 202;
const PXP: u8 = 203;
const MAG: u8 = 204;
const DUR: u8 = 205;
const UNNAMED: u8 = 206;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn avif(id: u32) -> Vec<u8> {
    record(
        b"AVIF",
        id,
        &[
            sub(b"EDID", b"AV\0"),
            sub(b"NAM0", &0f32.to_le_bytes()),
            sub(b"AVFL", &w(0)),
        ]
        .concat(),
    )
}
fn acbs(level: u16) -> Vec<u8> {
    let mut d = 0u32.to_le_bytes().to_vec();
    d.extend(0u16.to_le_bytes());
    d.extend(level.to_le_bytes());
    d.extend([0u8; 12]);
    sub(b"ACBS", &d)
}
fn prps(pairs: &[(u32, f32)]) -> Vec<u8> {
    let mut d = Vec::new();
    for (k, v) in pairs {
        d.extend(k.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    sub(b"PRPS", &d)
}
/// A CTDA: `op` 3 is greater or equal.
fn ctda(op: u8, value: f32, function: u16, p1: u32) -> Vec<u8> {
    let mut d = vec![0u8; 32];
    d[0] = op << 5;
    d[4..8].copy_from_slice(&value.to_le_bytes());
    d[8..10].copy_from_slice(&function.to_le_bytes());
    d[12..16].copy_from_slice(&w(p1));
    d[28..32].copy_from_slice(&(-1i32).to_le_bytes());
    sub(b"CTDA", &d)
}
fn mgef(id: u32, flags: u32, archetype: u32, av: u32) -> Vec<u8> {
    use fo4_plugin::effects as fx;
    let mut d = vec![0u8; fx::MGEF_DATA_SIZE];
    d[0..4].copy_from_slice(&w(flags));
    d[fx::MGEF_ARCHETYPE_AT..fx::MGEF_ARCHETYPE_AT + 4].copy_from_slice(&w(archetype));
    d[fx::MGEF_ACTOR_VALUE_AT..fx::MGEF_ACTOR_VALUE_AT + 4].copy_from_slice(&w(av));
    record(
        b"MGEF",
        id,
        &[sub(b"EDID", b"M\0"), sub(b"DATA", &d), sub(b"DNAM", b"\0")].concat(),
    )
}
fn efit(effect: u32, magnitude: f32, duration: u32) -> Vec<u8> {
    let mut e = magnitude.to_le_bytes().to_vec();
    e.extend(0u32.to_le_bytes());
    e.extend(duration.to_le_bytes());
    [sub(b"EFID", &w(effect)), sub(b"EFIT", &e)].concat()
}
fn perk_data(level: u8, ranks: u8) -> Vec<u8> {
    sub(b"DATA", &[0, level, ranks, 1, 0])
}
fn ability(spell: u32) -> Vec<u8> {
    [
        sub(b"PRKE", &[kind::ABILITY, 0, 0]),
        sub(b"DATA", &w(spell)),
        sub(b"PRKF", &[]),
    ]
    .concat()
}
/// An entry point entry with a float (EPFT 1) and condition tabs.
fn point(
    point: u8,
    function: u8,
    rank: u8,
    priority: u8,
    x: f32,
    tabs: &[(i8, Vec<u8>)],
) -> Vec<u8> {
    let mut v = vec![
        sub(b"PRKE", &[kind::ENTRY_POINT, rank, priority]),
        sub(b"DATA", &[point, function, tabs.len() as u8]),
    ];
    for (run_on, c) in tabs {
        v.push(sub(b"PRKC", &[*run_on as u8]));
        v.push(c.clone());
    }
    v.push(sub(b"EPFT", &[1]));
    v.push(sub(b"EPFD", &x.to_le_bytes()));
    v.push(sub(b"PRKF", &[]));
    v.concat()
}
fn perk(id: u32, head: &[Vec<u8>], entries: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![sub(b"EDID", b"K\0")];
    v.extend(head.iter().cloned());
    v.extend(entries.iter().cloned());
    record(b"PERK", id, &v.concat())
}

fn store() -> Store {
    let avifs: Vec<u8> = [HP, AP, CW, STR, END, AGI, DR, XP, INT]
        .into_iter()
        .flat_map(avif)
        .collect();
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let mut prkr = w(P_UNNAMED);
    prkr.push(0);
    let npcs = [
        record(
            b"NPC_",
            PB,
            &[
                sub(b"EDID", b"P\0"),
                acbs(2),
                sub(b"RNAM", &w(RACE)),
                prps(&[(STR, 3.0), (END, 1.0), (AGI, 1.0), (INT, 2.0)]),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NPC,
            &[
                sub(b"EDID", b"N\0"),
                acbs(1),
                sub(b"RNAM", &w(RACE)),
                sub(b"PRKR", &prkr),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NPCT,
            &[
                sub(b"EDID", b"T\0"),
                acbs(1),
                sub(b"RNAM", &w(RACE)),
                sub(b"TPLT", &w(NPC)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NPCP,
            &[sub(b"EDID", b"Q\0"), acbs(1), sub(b"RNAM", &w(RACE))].concat(),
        ),
    ]
    .concat();
    let mgefs = [
        mgef(M_STR, fo4_plugin::effects::flag::RECOVER, 0, STR),
        mgef(M_DR, 0, 34, DR),
    ]
    .concat();
    let spels = record(
        b"SPEL",
        AB,
        &[
            sub(b"EDID", b"S\0"),
            sub(b"SPIT", &[0u8; 36]),
            efit(M_STR, 2.0, 0),
            efit(M_DR, 25.0, 0),
        ]
        .concat(),
    );
    let alch = {
        let mut enit = 10i32.to_le_bytes().to_vec();
        enit.extend([0u8; 16]);
        record(
            b"ALCH",
            CHEM,
            &[
                sub(b"EDID", b"C\0"),
                sub(b"ENIT", &enit),
                efit(M_STR, 2.0, 10),
            ]
            .concat(),
        )
    };
    let mut av_entry = vec![
        sub(b"PRKE", &[kind::ENTRY_POINT, 0, 0]),
        sub(b"DATA", &[TAKEN, 14, 0]),
        sub(b"EPFT", &[8]),
    ];
    let mut epfd = w(STR);
    epfd.extend(0.1f32.to_le_bytes());
    av_entry.push(sub(b"EPFD", &epfd));
    av_entry.push(sub(b"PRKF", &[]));
    let perks = [
        perk(P_AB, &[perk_data(1, 1)], &[ability(AB)]),
        perk(
            P_DMG,
            &[perk_data(1, 1)],
            &[point(DEALT, 3, 0, 0, 1.5, &[(0, ctda(3, 3.0, 14, STR))])],
        ),
        perk(
            P_ADD,
            &[perk_data(1, 1)],
            &[point(DEALT, 2, 0, 1, 2.0, &[])],
        ),
        perk(P_XP, &[perk_data(1, 1)], &[point(PXP, 3, 0, 0, 1.5, &[])]),
        perk(P_AV, &[perk_data(1, 1)], &[av_entry.concat()]),
        perk(
            P_RANK,
            &[perk_data(1, 2)],
            &[point(DEALT, 3, 1, 0, 2.0, &[])],
        ),
        perk(
            P_UNNAMED,
            &[perk_data(1, 1)],
            &[point(UNNAMED, 2, 0, 0, 1.0, &[])],
        ),
        perk(
            P_REQ,
            &[
                ctda(3, 3.0, 277, INT),
                perk_data(5, 1),
                sub(b"NNAM", &w(P_REQ2)),
            ],
            &[],
        ),
        perk(P_REQ2, &[perk_data(1, 1)], &[]),
        perk(
            P_MAG,
            &[perk_data(1, 1)],
            &[point(MAG, 3, 0, 0, 2.0, &[]), point(DUR, 2, 0, 0, 5.0, &[])],
        ),
        perk(
            P_RUN1,
            &[perk_data(1, 1)],
            &[point(DEALT, 3, 0, 0, 3.0, &[(1, ctda(3, 3.0, 14, STR))])],
        ),
    ]
    .concat();
    let refs = [
        record(b"ACHR", A1, &sub(b"NAME", &w(NPC))),
        record(b"ACHR", A2, &sub(b"NAME", &w(NPCT))),
        record(b"ACHR", A3, &sub(b"NAME", &w(NPCP))),
    ]
    .concat();
    let cell = record(b"CELL", CELL, &sub(b"EDID", b"Room\0"));
    let cells = group(
        2,
        [0; 4],
        &[
            cell,
            group(6, CELL.to_le_bytes(), &group(9, CELL.to_le_bytes(), &refs)),
        ]
        .concat(),
    );
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(30u32.to_le_bytes());
    hedr.extend(0x9f0u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    for (sig, data) in [
        (*b"AVIF", avifs),
        (*b"RACE", race),
        (*b"NPC_", npcs),
        (*b"MGEF", mgefs),
        (*b"SPEL", spels),
        (*b"ALCH", alch),
        (*b"PERK", perks),
    ] {
        plugin.extend(group(0, sig, &data));
    }
    plugin.extend(group(0, *b"CELL", &cells));
    let sources: Vec<(String, Box<dyn ReadAt>)> =
        vec![("test.esm".into(), Box::new(Owned(plugin)))];
    Store::from_sources(
        fo4_core::Game::Fallout4,
        sources,
        Limits::default(),
        &Budget::new(8 << 20),
    )
    .unwrap()
}

fn rk(id: u32) -> String {
    crate::bind::record_key(&key(id))
}

fn avs(s: &Store) -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    for (r, id) in [
        (Role::Health, HP),
        (Role::ActionPoints, AP),
        (Role::CarryWeight, CW),
        (Role::Strength, STR),
        (Role::Endurance, END),
        (Role::Agility, AGI),
        (Role::Experience, XP),
        (Role::Intelligence, INT),
    ] {
        a.roles.insert(r, rk(id));
    }
    a.player_base = Some(key(PB));
    a.player_level = Some(a.start_level(s, MAX, &mut Used::new()).unwrap());
    a.xp = Some(0.0);
    a
}

/// Every switch of the model on, the six roles named.
fn all_on() -> Switches {
    let mut points = std::collections::BTreeMap::new();
    for (n, r) in [
        (DEALT, Point::DamageDealt),
        (TAKEN, Point::DamageTaken),
        (PXP, Point::Xp),
        (MAG, Point::EffectMagnitude),
        (DUR, Point::EffectDuration),
    ] {
        points.insert(n, r);
    }
    Switches {
        on: true,
        points,
        unnamed_other: true,
        functions: perks::FUNCTIONS.iter().map(|f| f.0).collect(),
        order_priority: true,
        entry_rank: true,
        tab_owner: true,
        abilities: true,
        archetype_34: true,
        run_actors: true,
        requirements: true,
        damage_dealt: true,
        damage_taken: true,
        xp_gain: true,
        effect_magnitude: true,
        effect_duration: true,
        set: Vec::new(),
    }
}

fn effect_switches() -> effects::Switches {
    effects::Switches {
        on: true,
        duration_real: true,
        recover_modifier: true,
        rate: true,
        instant: true,
        layer: Some(effects::Layer::Damage),
        ..effects::Switches::default()
    }
}

fn world(s: &Store, sw: Switches) -> crate::world::World {
    let mut w = crate::world::World::default();
    w.runstate.avs = avs(s);
    w.runstate.perks = true;
    w.player_base_object = Some(key(PB));
    w.effects.sw = effect_switches();
    w.perks.sw = sw;
    w
}

fn value(
    s: &Store,
    w: &mut crate::world::World,
    who: &Holder,
    av: u32,
) -> Result<f32, &'static str> {
    effects::advance(w);
    w.runstate.avs.value(s, MAX, who, &rk(av), &mut Used::new())
}

fn truth(
    t: Truth,
) -> impl FnMut(&mut crate::world::World, &Holder, &[Condition], usize, &str, &mut Used) -> Truth {
    move |_, _, _, _, _, _| t.clone()
}

fn give(s: &Store, w: &mut crate::world::World, who: &Holder, p: u32) {
    perks::add_perk(s, MAX, w, who, &key(p), &mut effects::no_facts);
}

fn dealt(
    s: &Store,
    w: &mut crate::world::World,
    x: f64,
    t: Truth,
) -> Result<perks::Applied, String> {
    let site = (
        w.perks.sw.damage_dealt,
        rules::PERK_DAMAGE_DEALT,
        "--perk-damage-dealt",
    );
    perks::entry_point(
        s,
        MAX,
        w,
        Point::DamageDealt,
        &Holder::Player,
        x,
        site,
        &mut truth(t),
    )
}

#[test]
fn the_reader_takes_the_perk_fields_as_stored() {
    let s = store();
    let b = Budget::new(MAX);
    let (r, p) = s.raw_with_plugin(&key(P_DMG), &b).unwrap().unwrap();
    let x = rec::Perk::decode(&r, s.order(), p).unwrap();
    assert_eq!((x.data.level, x.data.ranks, x.data.playable), (1, 1, 1));
    assert_eq!(x.conditions, None);
    assert_eq!(x.entries.len(), 1);
    let e = &x.entries[0];
    assert_eq!((e.kind, e.rank, e.priority), (kind::ENTRY_POINT, 0, 0));
    assert_eq!(e.point(), Some((DEALT, 3, 1)));
    assert_eq!(e.float(), Some(1.5));
    assert_eq!(e.tabs.len(), 1);
    assert_eq!(e.tabs[0].run_on, 0);
    assert_eq!(
        rec::conditions_at(&r, Some(e.tabs[0].first), &b)
            .unwrap()
            .len(),
        1
    );
    let (r, p) = s.raw_with_plugin(&key(P_AB), &b).unwrap().unwrap();
    let x = rec::Perk::decode(&r, s.order(), p).unwrap();
    assert_eq!(x.entries[0].body, Body::Ability(Some(key(AB))));
    // Own conditions before DATA, and NNAM.
    let (r, p) = s.raw_with_plugin(&key(P_REQ), &b).unwrap().unwrap();
    let x = rec::Perk::decode(&r, s.order(), p).unwrap();
    assert_eq!((x.data.level, x.next.clone()), (5, Some(key(P_REQ2))));
    assert_eq!(rec::conditions_at(&r, x.conditions, &b).unwrap().len(), 1);
    // EPFT 8: an AVIF and a float.
    let (r, p) = s.raw_with_plugin(&key(P_AV), &b).unwrap().unwrap();
    let x = rec::Perk::decode(&r, s.order(), p).unwrap();
    let e = &x.entries[0];
    assert_eq!(e.second_float(), Some(0.1));
    assert_eq!(rec::data_form(&r, e, s.order(), p).unwrap(), Some(key(STR)));
    // PRKR with its rank byte.
    let (r, p) = s.raw_with_plugin(&key(NPC), &b).unwrap().unwrap();
    assert_eq!(
        rec::base_perks(&r, s.order(), p).unwrap(),
        vec![(key(P_UNNAMED), 0)]
    );
    // A wrong type, a wrong size and an unclosed entry are errors.
    assert!(rec::Perk::decode(&r, s.order(), p).is_err());
    let mut bad = s.raw(&key(P_DMG), &b).unwrap().unwrap();
    let prkf = bad
        .subrecords
        .iter()
        .position(|x| x.signature == *b"PRKF")
        .unwrap();
    bad.subrecords[prkf].signature = *b"XXXX";
    assert!(rec::Perk::decode(&bad, s.order(), 0).is_err());
    let mut bad = s.raw(&key(P_DMG), &b).unwrap().unwrap();
    let prke = bad
        .subrecords
        .iter()
        .position(|x| x.signature == *b"PRKE")
        .unwrap();
    bad.subrecords[prke].signature = *b"DATA";
    assert!(
        rec::Perk::decode(&bad, s.order(), 0).is_err(),
        "two DATA before PRKE"
    );
}

#[test]
fn the_switches_parse_count_their_words_and_need_the_model() {
    let words = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let mut a = words(&["--perk-fn-add"]);
    assert!(Switches::take(&mut a).is_err(), "needs --perks");
    let mut a = words(&["--perks", "--perk-ability-archetype-34"]);
    assert!(Switches::take(&mut a).is_err(), "needs --perk-abilities");
    let mut a = words(&["--perks", "--perk-entry-point", "nothing", "3"]);
    assert!(Switches::take(&mut a).is_err());
    let mut a = words(&[
        "x",
        "--perks",
        "--perk-entry-point",
        "damage-dealt",
        "201",
        "--perk-fn-add",
        "--perk-fn-multiply",
        "--perk-entry-order-priority",
        "--perk-abilities",
        "--perk-ability-archetype-34",
        "--perk-damage-dealt",
        "--set-perk",
        "player",
        "test.esm:000950",
    ]);
    let n = a.len();
    let sw = Switches::take(&mut a).unwrap();
    assert_eq!(a, vec!["x".to_string()]);
    assert_eq!(sw.words(), n - 1);
    assert_eq!(sw.points.get(&201), Some(&Point::DamageDealt));
    assert_eq!(sw.set, vec![("player".to_string(), rk(P_AB))]);
    // The model, four switches, two functions, two assumptions.
    assert_eq!(sw.census_lines().len(), 1 + 4 + 2 + 2);
    assert_eq!(Switches::default().census_lines().len(), 0);
    assert_eq!(Switches::default().words(), 0);
}

#[test]
fn held_perks_are_the_base_list_and_the_runs_changes() {
    let s = store();
    let mut w = world(&s, all_on());
    let p = Holder::Player;
    assert!(perks::held(&s, MAX, &w, &p).unwrap().is_empty());
    give(&s, &mut w, &p, P_DMG);
    let h = perks::held(&s, MAX, &w, &p).unwrap();
    assert_eq!(h.get(&rk(P_DMG)).map(|x| x.1), Some(Some(0)));
    give(&s, &mut w, &p, P_DMG);
    let h = perks::held(&s, MAX, &w, &p).unwrap();
    assert_eq!(
        h.get(&rk(P_DMG)).map(|x| x.1),
        Some(Some(1)),
        "a second AddPerk: rank 1"
    );
    perks::remove_perk(&s, MAX, &mut w, &p, &key(P_DMG));
    assert!(perks::held(&s, MAX, &w, &p).unwrap().is_empty());
    // An actor's base list; a templated base is open.
    let a1 = Holder::Ref(key(A1));
    assert!(perks::held(&s, MAX, &w, &a1)
        .unwrap()
        .contains_key(&rk(P_UNNAMED)));
    assert_eq!(
        perks::held(&s, MAX, &w, &Holder::Ref(key(A2))),
        Err(perks::TEMPLATED)
    );
}

#[test]
fn entry_points_leave_the_number_open_unless_every_rule_they_need_is_on() {
    let s = store();
    // Off: the number unchanged and no rule.
    let mut w = world(&s, Switches::default());
    give(&s, &mut w, &Holder::Player, P_ADD);
    let got = dealt(&s, &mut w, 10.0, Truth::True).unwrap();
    assert_eq!((got.value, got.entries, got.rules.len()), (10.0, 0, 0));
    // No entry on the point: unchanged, the data decides.
    let mut w = world(&s, all_on());
    let got = dealt(&s, &mut w, 10.0, Truth::True).unwrap();
    assert_eq!((got.value, got.entries), (10.0, 0));
    // An index nobody names.
    let mut sw = all_on();
    sw.unnamed_other = false;
    let mut w = world(&s, sw);
    give(&s, &mut w, &Holder::Player, P_UNNAMED);
    let e = dealt(&s, &mut w, 10.0, Truth::True).unwrap_err();
    assert!(e.contains("206") && e.contains("--perk-entry-point"), "{e}");
    // The site, the function.
    for (cut, want) in [(0, "--perk-damage-dealt"), (1, "--perk-fn-add")] {
        let mut sw = all_on();
        if cut == 0 {
            sw.damage_dealt = false;
        } else {
            sw.functions.remove(&2);
        }
        let mut w = world(&s, sw);
        give(&s, &mut w, &Holder::Player, P_ADD);
        let e = dealt(&s, &mut w, 10.0, Truth::True).unwrap_err();
        assert!(e.contains(want), "{e}");
    }
    // Adding alone: 10 + 2.
    let mut w = world(&s, all_on());
    give(&s, &mut w, &Holder::Player, P_ADD);
    let got = dealt(&s, &mut w, 10.0, Truth::True).unwrap();
    assert_eq!((got.value, got.entries), (12.0, 1));
    assert!(got.rules.contains(&rules::PERK_FN_ADD));
    assert!(!got.rules.contains(&rules::PERK_ENTRY_ORDER_PRIORITY));
}

#[test]
fn order_rank_and_tabs_each_under_their_switch() {
    let s = store();
    // Multiplying (priority 0) and adding (priority 1): the order is a rule.
    let mut sw = all_on();
    sw.order_priority = false;
    let mut w = world(&s, sw);
    give(&s, &mut w, &Holder::Player, P_DMG);
    give(&s, &mut w, &Holder::Player, P_ADD);
    let e = dealt(&s, &mut w, 10.0, Truth::True).unwrap_err();
    assert!(e.contains("--perk-entry-order-priority"), "{e}");
    w.perks.sw.order_priority = true;
    let got = dealt(&s, &mut w, 10.0, Truth::True).unwrap();
    assert_eq!(got.value, 10.0 * 1.5 + 2.0);
    assert!(got.rules.contains(&rules::PERK_ENTRY_ORDER_PRIORITY));
    // A false tab skips the multiplying entry; an undetermined one is open
    // with its reason; without the tab rule, open.
    let got = dealt(&s, &mut w, 10.0, Truth::False).unwrap();
    assert_eq!(got.value, 12.0);
    let e = dealt(
        &s,
        &mut w,
        10.0,
        Truth::Undetermined(vec![Why {
            function: 14,
            why: "a test reason",
        }]),
    )
    .unwrap_err();
    assert!(e.contains("function 14: a test reason"), "{e}");
    w.perks.sw.tab_owner = false;
    assert!(dealt(&s, &mut w, 10.0, Truth::True)
        .unwrap_err()
        .contains("--perk-tab-owner"));
    // A tab run on 1 stays open.
    let mut w = world(&s, all_on());
    give(&s, &mut w, &Holder::Player, P_RUN1);
    assert!(dealt(&s, &mut w, 10.0, Truth::True)
        .unwrap_err()
        .contains("run on 1"));
    // A rank 1 entry: skipped at rank 0, applied at rank 1, open without
    // the rule.
    let mut w = world(&s, all_on());
    give(&s, &mut w, &Holder::Player, P_RANK);
    assert_eq!(dealt(&s, &mut w, 10.0, Truth::True).unwrap().value, 10.0);
    give(&s, &mut w, &Holder::Player, P_RANK);
    let got = dealt(&s, &mut w, 10.0, Truth::True).unwrap();
    assert_eq!(got.value, 20.0);
    assert!(got.rules.contains(&rules::PERK_ENTRY_RANK));
    w.perks.sw.entry_rank = false;
    assert!(dealt(&s, &mut w, 10.0, Truth::True)
        .unwrap_err()
        .contains("--perk-entry-rank"));
}

#[test]
fn an_actor_value_function_reads_the_holders_value() {
    let s = store();
    let mut w = world(&s, all_on());
    give(&s, &mut w, &Holder::Player, P_AV);
    let site = (true, rules::PERK_DAMAGE_TAKEN, "--perk-damage-taken");
    let got = perks::entry_point(
        &s,
        MAX,
        &mut w,
        Point::DamageTaken,
        &Holder::Player,
        10.0,
        site,
        &mut effects::no_facts,
    )
    .unwrap();
    // 10 x (1 + 3 x 0.1).
    assert!((got.value - 13.0).abs() < 1e-6, "{}", got.value);
    assert!(got
        .rules
        .contains(&rules::PERK_FN_MULTIPLY_ONE_PLUS_AV_MULT));
}

#[test]
fn an_ability_applies_while_held_through_the_effect_model() {
    let s = store();
    let p = Holder::Player;
    // Without the ability rule, its actor values are open.
    let mut sw = all_on();
    sw.abilities = false;
    sw.archetype_34 = false;
    let mut w = world(&s, sw);
    give(&s, &mut w, &p, P_AB);
    assert!(value(&s, &mut w, &p, STR).is_err());
    assert!(value(&s, &mut w, &p, DR).is_err());
    // With it: Strength 3 + 2; damage resistance only with the archetype 34
    // reading.
    let mut sw = all_on();
    sw.archetype_34 = false;
    let mut w = world(&s, sw);
    give(&s, &mut w, &p, P_AB);
    assert_eq!(value(&s, &mut w, &p, STR), Ok(5.0));
    assert!(value(&s, &mut w, &p, DR).is_err());
    let mut w = world(&s, all_on());
    let dr = value(&s, &mut w, &p, DR).unwrap();
    give(&s, &mut w, &p, P_AB);
    assert_eq!(value(&s, &mut w, &p, STR), Ok(5.0));
    assert_eq!(value(&s, &mut w, &p, DR), Ok(dr + 25.0));
    assert!(w.perks.used.contains(&rules::PERK_ABILITIES));
    assert!(w.effects.used.contains(&rules::PERK_ABILITY_ARCHETYPE_34));
    // A second AddPerk adds nothing; RemovePerk ends it.
    give(&s, &mut w, &p, P_AB);
    assert_eq!(value(&s, &mut w, &p, STR), Ok(5.0));
    perks::remove_perk(&s, MAX, &mut w, &p, &key(P_AB));
    assert_eq!(value(&s, &mut w, &p, STR), Ok(3.0));
    assert_eq!(value(&s, &mut w, &p, DR), Ok(dr));
}

#[test]
fn consumed_magnitude_and_duration_follow_their_points() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, all_on());
    give(&s, &mut w, &p, P_MAG);
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM), &mut effects::no_facts);
    // Strength +2 x 2 over 10 + 5 s.
    assert_eq!(value(&s, &mut w, &p, STR), Ok(7.0));
    let a = w
        .effects
        .active
        .iter()
        .find(|a| a.effect == rk(M_STR))
        .unwrap();
    assert_eq!(a.end, effects::End::At(15.0));
    // Without the magnitude site, the entry is open.
    let mut sw = all_on();
    sw.effect_magnitude = false;
    let mut w = world(&s, sw);
    give(&s, &mut w, &p, P_MAG);
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM), &mut effects::no_facts);
    assert!(value(&s, &mut w, &p, STR).is_err());
    // The perk model off: as before.
    let mut w = world(&s, Switches::default());
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM), &mut effects::no_facts);
    assert_eq!(value(&s, &mut w, &p, STR), Ok(5.0));
}

#[test]
fn requirements_are_reported_as_conditions() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, all_on());
    // Level 2 under the record's 5.
    assert_eq!(
        perks::requirements(&s, MAX, &mut w, &p, &key(P_REQ), &mut truth(Truth::True)),
        Ok(false)
    );
    w.runstate.avs.player_level = Some(5);
    assert_eq!(
        perks::requirements(&s, MAX, &mut w, &p, &key(P_REQ), &mut truth(Truth::True)),
        Ok(true)
    );
    assert_eq!(
        perks::requirements(&s, MAX, &mut w, &p, &key(P_REQ), &mut truth(Truth::False)),
        Ok(false)
    );
    // The next rank needs the perk whose NNAM names it.
    assert_eq!(
        perks::requirements(&s, MAX, &mut w, &p, &key(P_REQ2), &mut truth(Truth::True)),
        Ok(false)
    );
    give(&s, &mut w, &p, P_REQ);
    assert_eq!(
        perks::requirements(&s, MAX, &mut w, &p, &key(P_REQ2), &mut truth(Truth::True)),
        Ok(true)
    );
    // Reported on AddPerk, never enforced.
    assert!(w
        .perks
        .lines
        .iter()
        .any(|(_, l)| l.contains("requirements")));
}

fn call(name: &str, receiver: usize, args: Vec<Val>) -> NativeCall {
    NativeCall {
        script: "actor".into(),
        name: name.into(),
        receiver: Some(Val::Object(receiver)),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: "none".into(),
    }
}

#[test]
fn the_natives_follow_the_runs_state() {
    let s = store();
    let b = Budget::new(MAX);
    let mut w = world(&s, all_on());
    let pl = w.player("actor");
    let a3 = crate::data::record_object(&mut w, &s, &key(A3), "actor", &b).unwrap();
    let pk = crate::data::record_object(&mut w, &s, &key(P_XP), "perk", &b).unwrap();
    let mut ev = effects::no_facts;
    // AddPerk on the player, then a reward: 10 x 1.5.
    let r = perks::native(
        &s,
        MAX,
        &call("addperk", pl, vec![Val::Object(pk)]),
        &mut w,
        &mut ev,
    );
    assert!(matches!(r, Some(Reply::Value(Val::None))));
    let reward = NativeCall {
        script: "game".into(),
        name: "rewardplayerxp".into(),
        receiver: None,
        instance: None,
        args: vec![Val::Int(10), Val::Bool(true)],
        param_types: Vec::new(),
        return_type: "none".into(),
    };
    assert!(perks::native(&s, MAX, &reward, &mut w, &mut ev).is_some());
    assert_eq!(w.runstate.avs.xp, Some(15.0));
    // On an actor under --perk-run-actors: HasPerk from the run.
    let has = call("hasperk", a3, vec![Val::Object(pk)]);
    assert!(
        perks::native(&s, MAX, &has, &mut w, &mut ev).is_none(),
        "not changed: the base list"
    );
    perks::native(
        &s,
        MAX,
        &call("addperk", a3, vec![Val::Object(pk)]),
        &mut w,
        &mut ev,
    );
    assert!(matches!(
        perks::native(&s, MAX, &has, &mut w, &mut ev),
        Some(Reply::Value(Val::Bool(true)))
    ));
    perks::native(
        &s,
        MAX,
        &call("removeperk", a3, vec![Val::Object(pk)]),
        &mut w,
        &mut ev,
    );
    assert!(matches!(
        perks::native(&s, MAX, &has, &mut w, &mut ev),
        Some(Reply::Value(Val::Bool(false)))
    ));
    // Without the switch, an actor's AddPerk is left to the run state.
    w.perks.sw.run_actors = false;
    assert!(perks::native(
        &s,
        MAX,
        &call("addperk", a3, vec![Val::Object(pk)]),
        &mut w,
        &mut ev
    )
    .is_none());
    // The model off: nothing answered.
    w.perks.sw = Switches::default();
    assert!(perks::native(&s, MAX, &reward, &mut w, &mut ev).is_none());
}

#[test]
fn the_headless_example_two_perks_an_ability_and_a_damage_entry_point() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a = crate::data::record_object(&mut vm.world, &s, &key(A3), "actor", &b).unwrap();
    let p = vm.world.player("actor");
    let ab = crate::data::record_object(&mut vm.world, &s, &key(P_AB), "perk", &b).unwrap();
    let dm = crate::data::record_object(&mut vm.world, &s, &key(P_DMG), "perk", &b).unwrap();
    vm.world.runstate.avs = avs(&s);
    vm.world.runstate.perks = true;
    vm.world.player_base_object = Some(key(PB));
    let mut inv = Inventories::default();
    inv.on = true;
    inv.player_base = Some(key(PB));
    inv.max = MAX;
    vm.world.runstate.items = inv;
    vm.world.damage.sw = damage::Switches {
        model: true,
        resist: Some(key(DR)),
        outside_e2: true,
        ..damage::Switches::default()
    };
    vm.world.effects.sw = effect_switches();
    vm.world.perks.sw = all_on();
    let me = Holder::Player;
    let them = Holder::Ref(key(A3));
    let show = |vm: &mut Vm<'_>, who: &Holder, av: u32| {
        effects::advance(&mut vm.world);
        vm.world
            .runstate
            .avs
            .value(&s, MAX, who, &rk(av), &mut Used::new())
            .map_or_else(|e| format!("open ({e})"), |v| v.to_string())
    };
    vm.world.runstate.avs.set_base(&them, &rk(HP), 100.0);
    println!("example: a synthetic player gains two synthetic perks");
    println!(
        "  before: Strength {}, damage resistance {}, carry weight {}",
        show(&mut vm, &me, STR),
        show(&mut vm, &me, DR),
        show(&mut vm, &me, CW)
    );
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(10.0), false, &b).unwrap();
    println!(
        "  before: the player hits an actor (resistance 0) with D 10: {}",
        r.what
    );
    assert!(r.what.contains("loss 10.000000"), "{}", r.what);
    // The two perks through the host, as a script's AddPerk.
    for o in [ab, dm] {
        let c = call("addperk", p, vec![Val::Object(o)]);
        assert!(matches!(
            vm.host.call(&c, &mut vm.world),
            Reply::Value(Val::None)
        ));
    }
    let str_after = show(&mut vm, &me, STR);
    println!(
        "  after AddPerk (ability): Strength {}, damage resistance {}, carry weight {} ({}, {}, {})",
        str_after,
        show(&mut vm, &me, DR),
        show(&mut vm, &me, CW),
        rules::PERK_ABILITIES,
        rules::PERK_ABILITY_ARCHETYPE_34,
        rules::EFFECT_MODEL
    );
    assert_eq!(str_after, "5");
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(10.0), false, &b).unwrap();
    println!("  after AddPerk (damage dealt): the same hit: {}", r.what);
    assert!(r.what.contains("D 15 "), "{}", r.what);
    assert!(r.what.contains(rules::PERK_DAMAGE_DEALT), "{}", r.what);
    assert!(r.what.contains(rules::PERK_FN_MULTIPLY), "{}", r.what);
    assert!(r.what.contains(rules::PERK_TAB_OWNER), "{}", r.what);
    for (t, l) in &vm.world.perks.lines {
        println!("  perk model at {t} s: {l}");
    }
    for rule in [
        rules::PERK_MODEL,
        rules::PERK_ABILITIES,
        rules::PERK_DAMAGE_DEALT,
    ] {
        assert!(
            vm.rules.contains(rule) || vm.host.rules().contains(&rule),
            "{rule}"
        );
    }
}

#[test]
fn every_rule_of_the_perk_step_is_registered_and_pending() {
    let tsv = include_str!("../../../../spec/hypotheses.tsv");
    let mut all: Vec<&str> = perks::FUNCTIONS.iter().map(|f| f.2).collect();
    all.extend([
        rules::PERK_MODEL,
        rules::PERK_POINTS_CALLER,
        rules::PERK_ENTRY_ORDER_PRIORITY,
        rules::PERK_ENTRY_RANK,
        rules::PERK_TAB_OWNER,
        rules::PERK_ABILITIES,
        rules::PERK_ABILITY_ARCHETYPE_34,
        rules::PERK_RUN_ACTORS,
        rules::PERK_REQUIREMENTS,
        rules::PERK_DAMAGE_DEALT,
        rules::PERK_DAMAGE_TAKEN,
        rules::PERK_XP_GAIN,
        rules::PERK_EFFECT_MAGNITUDE,
        rules::PERK_EFFECT_DURATION,
        rules::COND_FN_277_BASE_ACTOR_VALUE,
    ]);
    for r in all {
        assert!(rules::ALL.contains(&r), "{r}");
        let row = tsv
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r}"));
        assert_eq!(row.split('\t').nth(5), Some("pending"), "{r}");
    }
}
