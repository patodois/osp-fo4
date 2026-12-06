//! AL1's readings over a synthetic plugin (no game data): the alias flag
//! bits "In Loaded Area" and "Closest" (`quest_alias_loaded_area_al1_v1`,
//! `quest_alias_closest_al1_v1`), a searched collection's order
//! (`quest_collection_search_order_al1_v1`), a script's `Start` on a quest
//! whose record stores a story event (`quest_start_event_refused_al1_v1`),
//! a script's `SetValue` on a constant global
//! (`vm_global_constant_set_refused_al1_v1`), and the pending
//! allow-disabled reading (`quest_alias_allow_disabled_v1`).
use super::quest::{group, key, record, sub, Owned};
use crate::{
    matchfill::{self, MatchIndex},
    preset,
    quest::{self, QuestHost},
    rules, runstate,
    track::{self, Place, Track},
    NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::typed::Store;
use std::rc::Rc;

/// Starts with the game; its aliases are listed at [`store`].
const Q: u32 = 0xa00;
/// Not a start-game quest; its record stores a story event.
const QE: u32 = 0xa01;
/// Not a start-game quest; no story event.
const QN: u32 = 0xa02;
const B1: u32 = 0xa10;
const B2: u32 = 0xa11;
const B3: u32 = 0xa12;
const B4: u32 = 0xa13;
/// The player's interior cell: P1 (B1, 500 units away), P2 (B1, 40), PD
/// (B3, initially disabled), PE (B3), PF (B4, initially disabled, with an
/// enable parent).
const C_A: u32 = 0xa20;
const P1: u32 = 0xa21;
const P2: u32 = 0xa22;
const PD: u32 = 0xa23;
const PE: u32 = 0xa24;
const PF: u32 = 0xa25;
/// Another interior cell: P3 (B2).
const C_B: u32 = 0xa30;
const P3: u32 = 0xa31;
const WS: u32 = 0xa40;
/// A constant global and a plain one.
const G_CONST: u32 = 0xa50;
const G_PLAIN: u32 = 0xa51;

const MAX: u64 = 1 << 24;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn ctda(function: u16, p1: u32) -> Vec<u8> {
    let mut d = vec![0u8; 32];
    d[4..8].copy_from_slice(&1.0f32.to_le_bytes());
    d[8..10].copy_from_slice(&function.to_le_bytes());
    d[12..16].copy_from_slice(&w(p1));
    d[28..32].copy_from_slice(&(-1i32).to_le_bytes());
    d
}
fn placed(sig: &[u8; 4], id: u32, base: u32, x: f32, rest: &[Vec<u8>]) -> Vec<u8> {
    let mut data = x.to_le_bytes().to_vec();
    data.extend([0u8; 20]);
    let mut d = [sub(b"NAME", &w(base)), sub(b"DATA", &data)].concat();
    for r in rest {
        d.extend(r);
    }
    record(sig, id, &d)
}
fn disabled(mut r: Vec<u8>) -> Vec<u8> {
    r[8..12].copy_from_slice(&matchfill::INITIALLY_DISABLED.to_le_bytes());
    r
}
fn alias(collection: bool, id: u32, flags: u32, base: u32) -> Vec<u8> {
    let mut v = Vec::new();
    if collection {
        v.extend(sub(b"ALCS", &w(id)));
        v.extend(sub(b"ALMI", &[0]));
    }
    v.extend(
        [
            sub(b"ALST", &w(id)),
            sub(b"ALID", b"A\0"),
            sub(b"FNAM", &w(flags)),
            sub(b"CTDA", &ctda(72, base)),
            sub(b"ALED", &[]),
        ]
        .concat(),
    );
    v
}

/// Q's aliases (`FNAM` bits: 0x2 optional, 0x20 in loaded area, 0x80
/// allow disabled, 0x2000 closest), each searched by one base:
/// 0 loaded, B1 (P1 and P2 in the loaded area);
/// 1 loaded and closest, B1;
/// 2 loaded, B2 (P3 in another cell);
/// 3 loaded and required, B2;
/// 4 a collection, B1;
/// 5 B3 (PD initially disabled, PE);
/// 6 allow disabled, B3;
/// 7 B4 (PF initially disabled with an enable parent).
fn store() -> Store {
    let mut dnam = 0x0001u16.to_le_bytes().to_vec();
    dnam.extend([30, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let qd = [
        sub(b"EDID", b"Q\0"),
        sub(b"DNAM", &dnam),
        sub(b"ANAM", &w(8)),
        alias(false, 0, 0x22, B1),
        alias(false, 1, 0x2022, B1),
        alias(false, 2, 0x22, B2),
        alias(false, 3, 0x20, B2),
        alias(true, 4, 0x2, B1),
        alias(false, 5, 0x2, B3),
        alias(false, 6, 0x82, B3),
        alias(false, 7, 0x2, B4),
    ]
    .concat();
    let mut not_start = 0u16.to_le_bytes().to_vec();
    not_start.extend([30, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let qe = [
        sub(b"EDID", b"E\0"),
        sub(b"DNAM", &not_start),
        sub(b"ENAM", b"ABCD"),
        sub(b"ANAM", &w(0)),
    ]
    .concat();
    let qn = [
        sub(b"EDID", b"N\0"),
        sub(b"DNAM", &not_start),
        sub(b"ANAM", &w(0)),
    ]
    .concat();
    let quests = [
        record(b"QUST", Q, &qd),
        record(b"QUST", QE, &qe),
        record(b"QUST", QN, &qn),
    ]
    .concat();
    let stats = [B1, B2, B3, B4]
        .map(|b| record(b"STAT", b, &sub(b"EDID", b"S\0")))
        .concat();
    let mut xesp = w(P1);
    xesp.extend([0u8; 4]);
    let interior = |id: u32, refs: Vec<u8>| {
        let d = [sub(b"EDID", b"C\0"), sub(b"DATA", &1u16.to_le_bytes())].concat();
        [
            record(b"CELL", id, &d),
            group(6, id.to_le_bytes(), &group(9, id.to_le_bytes(), &refs)),
        ]
        .concat()
    };
    let cells = group(
        2,
        [0; 4],
        &[
            interior(
                C_A,
                [
                    placed(b"REFR", P1, B1, 500.0, &[]),
                    placed(b"REFR", P2, B1, 40.0, &[]),
                    disabled(placed(b"REFR", PD, B3, 10.0, &[])),
                    placed(b"REFR", PE, B3, 20.0, &[]),
                    disabled(placed(b"REFR", PF, B4, 30.0, &[sub(b"XESP", &xesp)])),
                ]
                .concat(),
            ),
            interior(C_B, placed(b"REFR", P3, B2, 0.0, &[])),
        ]
        .concat(),
    );
    let ws = record(b"WRLD", WS, &sub(b"EDID", b"W\0"));
    let glob = |id: u32, constant: bool| {
        let mut r = record(
            b"GLOB",
            id,
            &[
                sub(b"EDID", b"G\0"),
                sub(b"FNAM", b"f"),
                sub(b"FLTV", &5.0f32.to_le_bytes()),
            ]
            .concat(),
        );
        if constant {
            r[8..12].copy_from_slice(&runstate::CONSTANT_GLOBAL.to_le_bytes());
        }
        r
    };
    let globs = [glob(G_CONST, true), glob(G_PLAIN, false)].concat();
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(30u32.to_le_bytes());
    hedr.extend(0xa90u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    plugin.extend(group(0, *b"GLOB", &globs));
    plugin.extend(group(0, *b"STAT", &stats));
    plugin.extend(group(0, *b"QUST", &quests));
    plugin.extend(group(0, *b"CELL", &cells));
    plugin.extend(group(0, *b"WRLD", &ws));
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

fn info(s: &Store, q: u32) -> quest::QuestInfo {
    quest::QuestInfo::load(s, &key(q), &Budget::new(MAX))
        .unwrap()
        .unwrap()
}

fn call(script: &str, name: &str, receiver: usize, args: Vec<Val>, ret: &str) -> NativeCall {
    NativeCall {
        script: script.into(),
        name: name.into(),
        receiver: Some(Val::Object(receiver)),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: ret.into(),
    }
}

fn alias_object(vm: &mut Vm<'_>, id: u32, ty: &str) -> usize {
    vm.world.keyed_object(
        "alias",
        &format!("{}#alias:{id}", crate::bind::record_key(&key(Q))),
        ty,
    )
}

/// A new game with the search on, the player standing in `C_A` at the
/// origin from second 0, and Q started at second 0.
fn new_game<'l>(vm: &mut Vm<'l>, s: &Store) {
    let b = Budget::new(MAX);
    vm.world.quests.scenario = quest::Scenario::NewGame;
    vm.world.quests.collection_fills = true;
    vm.world.quests.matcher = Some(Rc::new(MatchIndex::read(s, &b)));
    let track = Track::parse(&format!("0 test.esm:{C_A:08X} 0 0 0\n")).unwrap();
    vm.world.place = Place::load(s, track, track::Switches::default(), &b).unwrap();
    vm.world.quests.state(&info(s, Q)).started_at = Some(0.0);
}

fn get(vm: &mut Vm<'_>, id: u32) -> Reply {
    let a = alias_object(vm, id, "referencealias");
    let c = call(
        "referencealias",
        "getreference",
        a,
        vec![],
        "objectreference",
    );
    vm.host.call(&c, &mut vm.world)
}

fn object(vm: &mut Vm<'_>, s: &Store, id: u32) -> usize {
    crate::data::record_object(
        &mut vm.world,
        s,
        &key(id),
        "objectreference",
        &Budget::new(MAX),
    )
    .unwrap()
}

#[test]
fn the_index_reads_each_alias_flag_word_and_each_enable_parent() {
    let s = store();
    let i = info(&s, Q);
    assert_eq!(i.search_flags[&1], 0x2022);
    assert_eq!(i.search_flags[&6], 0x82);
    let ix = MatchIndex::read(&s, &Budget::new(MAX));
    let at = |k: u32| ix.refs.iter().position(|r| *r == key(k)).unwrap();
    assert!(ix.disabled[at(PF)] && ix.parented[at(PF)]);
    assert!(ix.disabled[at(PD)] && !ix.parented[at(PD)]);
    assert!(!ix.parented[at(P1)]);
}

#[test]
fn the_loaded_area_is_the_players_interior_cell_or_two_grid_squares_of_the_worldspace() {
    let s = store();
    let (ws, ca, cb) = (key(WS), key(C_A), key(C_B));
    let sq = track::GRID_SQUARE;
    // An interior cell: the whole cell, and nothing elsewhere.
    assert!(track::loaded_area(
        &s,
        &ca,
        [0.0; 3],
        &ca,
        [9.0e4, 0.0, 0.0]
    ));
    assert!(!track::loaded_area(&s, &ca, [0.0; 3], &cb, [0.0; 3]));
    // A worldspace: up to two grid squares from the player's square.
    assert!(track::loaded_area(
        &s,
        &ws,
        [10.0, 10.0, 0.0],
        &ws,
        [2.0 * sq + 10.0, -sq, 0.0]
    ));
    assert!(!track::loaded_area(
        &s,
        &ws,
        [10.0, 10.0, 0.0],
        &ws,
        [3.0 * sq + 10.0, 0.0, 0.0]
    ));
    assert!(!track::loaded_area(&s, &ws, [0.0; 3], &ca, [0.0; 3]));
}

#[test]
fn a_loaded_area_alias_is_empty_closest_or_open_only_under_its_switch() {
    let s = store();
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    new_game(&mut vm, &s);
    let (p1, p2) = (object(&mut vm, &s, P1), object(&mut vm, &s, P2));
    // Off: the search ignores the bits; the order switch takes the first
    // in placement order, the engine's old choice.
    vm.world.quests.match_order = true;
    assert!(matches!(get(&mut vm, 1), Reply::Value(Val::Object(o)) if o == p1));
    assert!(matches!(get(&mut vm, 2), Reply::Value(Val::Object(_))));
    assert!(!vm.host.rules().contains(&rules::ALIAS_LOADED_AREA_AL1));
    vm.world.quests.match_order = false;
    vm.world.quests.match_loaded = true;
    // Closest: P2, 40 units away, not P1 at 500.
    assert!(matches!(get(&mut vm, 1), Reply::Value(Val::Object(o)) if o == p2));
    assert!(vm.host.rules().contains(&rules::ALIAS_LOADED_AREA_AL1));
    assert!(vm.host.rules().contains(&rules::ALIAS_CLOSEST_AL1));
    // Two loaded matches and no Closest bit: open, unless the pending
    // order picks.
    assert!(matches!(get(&mut vm, 0), Reply::Undetermined));
    // No candidate in the loaded area: an optional alias stays empty...
    assert!(matches!(get(&mut vm, 2), Reply::Value(Val::None)));
    // ...and a required one is open.
    assert!(matches!(get(&mut vm, 3), Reply::Undetermined));
    let counts = &vm.world.quests.match_counts;
    assert!(
        counts.contains_key("reference alias in the loaded area\tthe closest matching candidate")
    );
    assert!(counts
        .keys()
        .any(|k| k.starts_with("reference alias in the loaded area\tempty")));
    for r in [rules::ALIAS_LOADED_AREA_AL1, rules::ALIAS_CLOSEST_AL1] {
        assert_eq!(rules::status(r), Some("supported"), "{r}");
        assert!(rules::MEASURED.contains(&r));
    }
}

#[test]
fn a_loaded_area_alias_whose_candidate_came_near_later_is_open() {
    let s = store();
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    new_game(&mut vm, &s);
    vm.world.quests.match_loaded = true;
    // The player walks into C_B at second 10; the alias is read at 20.
    let t = format!("0 test.esm:{C_A:08X} 0 0 0\n10 test.esm:{C_B:08X} 0 0 0\n");
    vm.world.place = Place::load(
        &s,
        Track::parse(&t).unwrap(),
        track::Switches::default(),
        &Budget::new(MAX),
    )
    .unwrap();
    vm.world.now[crate::world::Clock::Real as usize] = 20.0;
    assert!(matches!(get(&mut vm, 2), Reply::Undetermined));
    // Without a track the player's place is not known: open.
    let mut l2 = super::quest::library();
    let mut host2 = QuestHost::new(&s, MAX);
    let mut vm2 = Vm::new(&mut l2, &mut host2);
    new_game(&mut vm2, &s);
    vm2.world.place = Place::default();
    vm2.world.quests.match_loaded = true;
    assert!(matches!(get(&mut vm2, 2), Reply::Undetermined));
}

#[test]
fn a_searched_collection_answers_its_count_and_set_but_never_an_order() {
    let s = store();
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    new_game(&mut vm, &s);
    // Even with the pending order switch on.
    vm.world.quests.match_order = true;
    let c4 = alias_object(&mut vm, 4, "refcollectionalias");
    let c = |vm: &mut Vm<'_>, name: &str, args: Vec<Val>| {
        let x = call("refcollectionalias", name, c4, args, "int");
        vm.host.call(&x, &mut vm.world)
    };
    assert!(matches!(
        c(&mut vm, "getcount", vec![]),
        Reply::Value(Val::Int(2))
    ));
    assert!(matches!(
        c(&mut vm, "getat", vec![Val::Int(0)]),
        Reply::Undetermined
    ));
    let (p1, p3) = (object(&mut vm, &s, P1), object(&mut vm, &s, P3));
    assert!(matches!(
        c(&mut vm, "find", vec![Val::Object(p1)]),
        Reply::Undetermined
    ));
    assert!(matches!(
        c(&mut vm, "find", vec![Val::Object(p3)]),
        Reply::Value(Val::Int(-1))
    ));
    assert!(vm
        .host
        .rules()
        .contains(&rules::COLLECTION_SEARCH_ORDER_AL1));
    assert!(!vm.host.rules().contains(&rules::ALIAS_MATCH_ORDER));
}

#[test]
fn the_allow_disabled_reading_leaves_out_an_unparented_disabled_candidate_only_under_its_switch() {
    let s = store();
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    new_game(&mut vm, &s);
    let (pd, pe) = (object(&mut vm, &s, PD), object(&mut vm, &s, PE));
    // Off: an initially disabled match leaves the search open.
    assert!(matches!(get(&mut vm, 5), Reply::Undetermined));
    // (A run keeps a search's answer; the test turns the switch on
    // between two reads, so it drops it.)
    vm.world.quests.match_found.clear();
    vm.world.quests.match_allow_disabled = true;
    // Without the bit: PD is left out, PE fills.
    assert!(matches!(get(&mut vm, 5), Reply::Value(Val::Object(o)) if o == pe));
    assert!(vm.host.rules().contains(&rules::ALIAS_ALLOW_DISABLED));
    // With the bit: PD and PE both match; the pending order picks PD.
    assert!(matches!(get(&mut vm, 6), Reply::Undetermined));
    vm.world.quests.match_order = true;
    assert!(matches!(get(&mut vm, 6), Reply::Value(Val::Object(o)) if o == pd));
    // An enable parent keeps a disabled candidate in: still open.
    assert!(matches!(get(&mut vm, 7), Reply::Undetermined));
    assert_eq!(rules::status(rules::ALIAS_ALLOW_DISABLED), Some("pending"));
    assert!(rules::ALL.contains(&rules::ALIAS_ALLOW_DISABLED));
}

fn start(vm: &mut Vm<'_>, s: &Store, q: u32) -> Reply {
    let o =
        crate::data::record_object(&mut vm.world, s, &key(q), "quest", &Budget::new(MAX)).unwrap();
    let c = call("quest", "start", o, vec![], "bool");
    vm.host.call(&c, &mut vm.world)
}

#[test]
fn a_scripts_start_of_a_quest_storing_a_story_event_is_refused_only_under_its_switch() {
    let s = store();
    assert!(quest::stores_story_event(&info(&s, QE)));
    assert!(!quest::stores_story_event(&info(&s, QN)));
    // Off: Start starts it, as before.
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    vm.world.quests.scenario = quest::Scenario::NewGame;
    assert!(matches!(
        start(&mut vm, &s, QE),
        Reply::Value(Val::Bool(true))
    ));
    // On: false, and the quest does not run.
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    vm.world.quests.scenario = quest::Scenario::NewGame;
    vm.world.quests.start_event_refused = true;
    assert!(matches!(
        start(&mut vm, &s, QE),
        Reply::Value(Val::Bool(false))
    ));
    assert_eq!(vm.world.quests.state(&info(&s, QE)).running, Some(false));
    assert!(vm
        .host
        .rules()
        .contains(&rules::QUEST_START_EVENT_REFUSED_AL1));
    // A quest without a story event starts.
    assert!(matches!(
        start(&mut vm, &s, QN),
        Reply::Value(Val::Bool(true))
    ));
    assert_eq!(vm.world.quests.state(&info(&s, QN)).running, Some(true));
    assert_eq!(
        rules::status(rules::QUEST_START_EVENT_REFUSED_AL1),
        Some("supported")
    );
}

#[test]
fn a_scripts_set_value_on_a_constant_global_changes_nothing_only_under_its_switch() {
    let s = store();
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let b = Budget::new(MAX);
    let g = |w: &mut crate::World, id: u32| {
        crate::data::record_object(w, &s, &key(id), "globalvariable", &b).unwrap()
    };
    let gc = g(w, G_CONST);
    let set = |o: usize| {
        call(
            "globalvariable",
            "setvalue",
            o,
            vec![Val::Float(9.0)],
            "none",
        )
    };
    let get = |o: usize| call("globalvariable", "getvalue", o, vec![], "float");
    w.runstate.globals = true;
    // Off: the run's value replaces the stored one.
    runstate::native(&s, MAX, &set(gc), w);
    assert!(matches!(
        runstate::native(&s, MAX, &get(gc), w),
        Some(Reply::Value(Val::Float(x))) if x == 9.0
    ));
    // On: refused; GetValue keeps answering the stored value.
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let (gc, gp) = (g(w, G_CONST), g(w, G_PLAIN));
    w.runstate.globals = true;
    w.runstate.constant_refused = true;
    assert!(matches!(
        runstate::native(&s, MAX, &set(gc), w),
        Some(Reply::Value(Val::None))
    ));
    assert!(runstate::native(&s, MAX, &get(gc), w).is_none());
    assert!(w
        .runstate
        .used
        .contains(&rules::GLOBAL_CONSTANT_REFUSED_AL1));
    // A global that is not constant still takes the value.
    runstate::native(&s, MAX, &set(gp), w);
    assert!(matches!(
        runstate::native(&s, MAX, &get(gp), w),
        Some(Reply::Value(Val::Float(x))) if x == 9.0
    ));
    assert_eq!(
        rules::status(rules::GLOBAL_CONSTANT_REFUSED_AL1),
        Some("supported")
    );
}

#[test]
fn the_preset_turns_on_al1s_measured_rules_and_holds_the_pending_reading() {
    let sel = preset::selected();
    for f in [
        "--alias-match-loaded",
        "--quest-start-event-refused",
        "--global-constant-refused",
    ] {
        assert!(sel.iter().any(|e| e.flag == f), "{f}");
    }
    assert!(!sel.iter().any(|e| e.flag == "--alias-match-allow-disabled"));
}
