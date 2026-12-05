//! The inventory model (`crate::invstore`, `crate::invstore_run`), its
//! record readers (`fo4_plugin::items`), condition function 47 and the
//! item natives over a synthetic plugin (no game data).
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder},
    cond::{eval_one, StaticFacts, Truth},
    invstore::{self, Inventories, Used},
    quest::QuestHost,
    rules, runstate, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{actor::Context, condition::Ctda, items, typed::Store};

const M1: u32 = 0x900;
const M2: u32 = 0x901;
const A1: u32 = 0x902;
const A2: u32 = 0x903;
const W1: u32 = 0x904;
const K1: u32 = 0x905;
const P1: u32 = 0x906;
/// One entry: 2 of M1 at level 1.
const L_ONE: u32 = 0x910;
/// M2 or K1 at level 1, every level compared.
const L_PICK: u32 = 0x911;
/// Every entry: 1 of M1 and 3 of M2.
const L_ALL: u32 = 0x912;
/// M1 at level 1, M2 at level 5: only the highest at or below.
const L_LEVEL: u32 = 0x913;
/// A chance of nothing of 100.
const L_NONE: u32 = 0x914;
/// With an LVLG.
const L_GLOB: u32 = 0x915;
const GLOB: u32 = 0x916;
const C1: u32 = 0x920;
const RACE: u32 = 0x930;
const PB: u32 = 0x931;
const N1: u32 = 0x932;
const NT: u32 = 0x933;
const O1: u32 = 0x934;
const STAT: u32 = 0x940;
const CELL: u32 = 0x950;
const R_C1: u32 = 0x951;
const A_N1: u32 = 0x952;
const A_NT: u32 = 0x953;
const R_M: u32 = 0x954;
const R_S: u32 = 0x955;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn vw(value: i32, weight: f32, extra: usize) -> Vec<u8> {
    let mut d = value.to_le_bytes().to_vec();
    d.extend(weight.to_le_bytes());
    d.extend(vec![0u8; extra]);
    sub(b"DATA", &d)
}
fn cnto(item: u32, n: i32) -> Vec<u8> {
    let mut d = w(item);
    d.extend(n.to_le_bytes());
    sub(b"CNTO", &d)
}
fn lvlo(level: u16, item: u32, count: u16, byte10: u8) -> Vec<u8> {
    let mut d = level.to_le_bytes().to_vec();
    d.extend([0, 0]);
    d.extend(w(item));
    d.extend(count.to_le_bytes());
    d.extend([byte10, 0]);
    sub(b"LVLO", &d)
}
fn lvli(id: u32, none: u8, flags: u8, entries: &[Vec<u8>], extra: &[u8]) -> Vec<u8> {
    let mut d = sub(b"EDID", b"L\0");
    d.extend(sub(b"LVLD", &[none]));
    d.extend(sub(b"LVLM", &[0]));
    d.extend(sub(b"LVLF", &[flags]));
    d.extend(extra);
    d.extend(sub(b"LLCT", &[entries.len() as u8]));
    for e in entries {
        d.extend(e);
    }
    record(b"LVLI", id, &d)
}
fn acbs(level: u16) -> Vec<u8> {
    let mut d = 0u32.to_le_bytes().to_vec();
    d.extend(0u16.to_le_bytes());
    d.extend(level.to_le_bytes());
    d.extend([0u8; 12]);
    sub(b"ACBS", &d)
}

fn store() -> Store {
    let misc = [
        record(b"MISC", M1, &[sub(b"EDID", b"M\0"), vw(5, 0.5, 0)].concat()),
        record(b"MISC", M2, &[sub(b"EDID", b"M\0"), vw(1, 2.0, 0)].concat()),
    ]
    .concat();
    let armo = [
        record(
            b"ARMO",
            A1,
            &[sub(b"EDID", b"A\0"), sub(b"BOD2", &w(0b01)), vw(10, 3.0, 4)].concat(),
        ),
        record(
            b"ARMO",
            A2,
            &[sub(b"EDID", b"A\0"), sub(b"BOD2", &w(0b11)), vw(20, 4.0, 4)].concat(),
        ),
    ]
    .concat();
    let weap = record(
        b"WEAP",
        W1,
        &[sub(b"EDID", b"W\0"), sub(b"DNAM", &[0; 132])].concat(),
    );
    let keym = record(b"KEYM", K1, &[sub(b"EDID", b"K\0"), vw(0, 0.0, 0)].concat());
    let alch = record(
        b"ALCH",
        P1,
        &[
            sub(b"EDID", b"P\0"),
            sub(b"DATA", &0.25f32.to_le_bytes()),
            sub(b"ENIT", &[&7i32.to_le_bytes()[..], &[0u8; 16]].concat()),
        ]
        .concat(),
    );
    let glob = record(b"GLOB", GLOB, &sub(b"EDID", b"G\0"));
    let lists = [
        lvli(L_ONE, 0, 0, &[lvlo(1, M1, 2, 0)], &[]),
        lvli(L_PICK, 0, 1, &[lvlo(1, M2, 1, 0), lvlo(1, K1, 1, 0)], &[]),
        lvli(L_ALL, 0, 4, &[lvlo(1, M1, 1, 0), lvlo(1, M2, 3, 0)], &[]),
        lvli(L_LEVEL, 0, 0, &[lvlo(1, M1, 1, 0), lvlo(5, M2, 1, 0)], &[]),
        lvli(L_NONE, 100, 0, &[lvlo(1, M1, 1, 0)], &[]),
        lvli(L_GLOB, 0, 0, &[lvlo(1, M1, 1, 0)], &sub(b"LVLG", &w(GLOB))),
    ]
    .concat();
    let cont = record(
        b"CONT",
        C1,
        &[
            sub(b"EDID", b"C\0"),
            cnto(M1, 3),
            cnto(L_ONE, 1),
            cnto(L_PICK, 1),
        ]
        .concat(),
    );
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let otft = record(
        b"OTFT",
        O1,
        &[sub(b"EDID", b"O\0"), sub(b"INAM", &w(A1))].concat(),
    );
    let npcs = [
        record(
            b"NPC_",
            PB,
            &[
                sub(b"EDID", b"P\0"),
                acbs(1),
                sub(b"RNAM", &w(RACE)),
                sub(b"DOFT", &w(O1)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            N1,
            &[
                sub(b"EDID", b"N\0"),
                acbs(3),
                sub(b"RNAM", &w(RACE)),
                cnto(M2, 1),
                cnto(L_LEVEL, 1),
                sub(b"DOFT", &w(O1)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NT,
            &[
                sub(b"EDID", b"T\0"),
                acbs(1),
                sub(b"TPLT", &w(N1)),
                sub(b"RNAM", &w(RACE)),
            ]
            .concat(),
        ),
    ]
    .concat();
    let refs = [
        record(b"REFR", R_C1, &sub(b"NAME", &w(C1))),
        record(b"ACHR", A_N1, &sub(b"NAME", &w(N1))),
        record(b"ACHR", A_NT, &sub(b"NAME", &w(NT))),
        record(b"REFR", R_M, &sub(b"NAME", &w(M1))),
        record(b"REFR", R_S, &sub(b"NAME", &w(STAT))),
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
    hedr.extend(0x990u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    for (sig, data) in [
        (*b"GLOB", glob),
        (*b"KEYM", keym),
        (*b"MISC", misc),
        (*b"ALCH", alch),
        (*b"ARMO", armo),
        (*b"WEAP", weap),
        (*b"LVLI", lists),
        (*b"CONT", cont),
        (*b"RACE", race),
        (*b"OTFT", otft),
        (*b"NPC_", npcs),
        (*b"STAT", record(b"STAT", STAT, &sub(b"EDID", b"S\0"))),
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

const MAX: u64 = 1 << 24;

fn rk(id: u32) -> String {
    crate::bind::record_key(&key(id))
}

/// The actor-value store on, only for levels: the player at `level`.
fn levels(level: i32) -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    a.player_base = Some(key(PB));
    a.player_level = Some(level);
    a
}

fn model(seed: Option<u64>) -> Inventories {
    let mut i = Inventories::default();
    i.on = true;
    i.seed = seed;
    i.player_base = Some(key(PB));
    i.max = MAX;
    i
}

#[test]
fn the_readers_take_entries_lists_values_weights_slots_and_outfits() {
    let s = store();
    let b = Budget::new(MAX);
    let (c, p) = s.raw_with_plugin(&key(C1), &b).unwrap().unwrap();
    let es = items::item_entries(&c, s.order(), p, &b).unwrap();
    assert_eq!(es.len(), 3);
    assert_eq!((es[0].item.clone(), es[0].count), (Some(key(M1)), 3));
    let (l, lp) = s.raw_with_plugin(&key(L_ALL), &b).unwrap().unwrap();
    let l = items::LeveledItem::decode(&l, s.order(), lp, &b).unwrap();
    assert_eq!(l.flags, Some(items::LVLF_USE_ALL));
    assert_eq!(l.entries[1].count, 3);
    assert_eq!(l.entries[1].item, Some(key(M2)));
    assert!(l.global.is_none() && l.unread_fields.is_empty());
    let (g, gp) = s.raw_with_plugin(&key(L_GLOB), &b).unwrap().unwrap();
    let g = items::LeveledItem::decode(&g, s.order(), gp, &b).unwrap();
    assert_eq!(g.global, Some(key(GLOB)));
    let get = |id: u32| s.raw(&key(id), &b).unwrap().unwrap();
    assert_eq!(
        items::value_weight(&get(M1)).unwrap(),
        Some(items::ValueWeight {
            value: 5,
            weight: 0.5
        })
    );
    assert_eq!(items::value_weight(&get(A1)).unwrap().unwrap().weight, 3.0);
    assert_eq!(
        items::value_weight(&get(P1)).unwrap(),
        Some(items::ValueWeight {
            value: 7,
            weight: 0.25
        })
    );
    assert_eq!(
        items::value_weight(&get(W1)).unwrap(),
        None,
        "WEAP is not read"
    );
    assert_eq!(items::slots(&get(A2)).unwrap(), Some(0b11));
    let (n, np) = s.raw_with_plugin(&key(N1), &b).unwrap().unwrap();
    assert_eq!(
        items::default_outfit(&n, s.order(), np).unwrap(),
        Some(key(O1))
    );
    let (o, op) = s.raw_with_plugin(&key(O1), &b).unwrap().unwrap();
    assert_eq!(
        items::outfit_items(&o, s.order(), op).unwrap(),
        vec![key(A1)]
    );
    // Wrong types are refused.
    assert!(items::item_entries(&get(M1), s.order(), 0, &b).is_err());
    assert!(items::LeveledItem::decode(&get(M1), s.order(), 0, &b).is_err());
}

#[test]
fn a_container_starts_from_its_entries_and_a_choice_without_a_source_stays_open() {
    let s = store();
    let mut used = Used::new();
    let mut av = levels(1);
    let c = Holder::Ref(key(R_C1));
    let mut m = model(None);
    // 3 of M1 and the one-entry list's 2; the pick between M2 and K1 is open.
    assert_eq!(
        m.count(&s, MAX, &c, &rk(M1), Some(&mut av), &mut used),
        Ok(5)
    );
    assert!(m
        .count(&s, MAX, &c, &rk(M2), Some(&mut av), &mut used)
        .is_err());
    assert!(m
        .count(&s, MAX, &c, &rk(K1), Some(&mut av), &mut used)
        .is_err());
    assert_eq!(
        m.count(&s, MAX, &c, &rk(A1), Some(&mut av), &mut used),
        Ok(0)
    );
    assert!(used.contains(rules::INVENTORY_START));
    assert!(used.contains(rules::INVENTORY_LEVELED));
    assert!(!used.contains(rules::INVENTORY_DRAW_SEEDED));
    assert!(m.draws.is_empty());
    // Without a level (the store off) every leveled item is open.
    let mut m = model(None);
    assert!(m.count(&s, MAX, &c, &rk(M1), None, &mut used).is_err());
    // With the declared source, one of M2 and K1, the same each run.
    let mut used = Used::new();
    let mut m = model(Some(7));
    let two = m
        .count(&s, MAX, &c, &rk(M2), Some(&mut av), &mut used)
        .unwrap()
        + m.count(&s, MAX, &c, &rk(K1), Some(&mut av), &mut used)
            .unwrap();
    assert_eq!(two, 1);
    assert!(used.contains(rules::INVENTORY_DRAW_SEEDED));
    assert_eq!(m.draws.len(), 1);
    assert!(m.draws[0].contains(invstore::SOURCE_WORDS));
    let mut again = model(Some(7));
    let _ = again.count(&s, MAX, &c, &rk(M2), Some(&mut av), &mut used);
    assert_eq!(again.draws, m.draws);
}

#[test]
fn leveled_lists_follow_level_flags_chance_and_unread_fields() {
    let s = store();
    let mut used = Used::new();
    let p = Holder::Player;
    for (level, m1, m2) in [(1, 1, 0), (5, 0, 1)] {
        let mut av = levels(level);
        let mut m = model(None);
        m.add(&s, MAX, &p, &key(L_LEVEL), 1, Some(&mut av), &mut used);
        assert_eq!(
            m.count(&s, MAX, &p, &rk(M1), Some(&mut av), &mut used),
            Ok(m1),
            "level {level}"
        );
        assert_eq!(
            m.count(&s, MAX, &p, &rk(M2), Some(&mut av), &mut used),
            Ok(m2)
        );
    }
    let mut av = levels(1);
    let mut m = model(None);
    // Every entry, times the count given: 2 x (1, 3).
    m.add(&s, MAX, &p, &key(L_ALL), 2, Some(&mut av), &mut used);
    assert_eq!(
        m.count(&s, MAX, &p, &rk(M1), Some(&mut av), &mut used),
        Ok(2)
    );
    assert_eq!(
        m.count(&s, MAX, &p, &rk(M2), Some(&mut av), &mut used),
        Ok(6)
    );
    // A chance of nothing of 100 gives nothing; an LVLG leaves it open.
    m.add(&s, MAX, &p, &key(L_NONE), 1, Some(&mut av), &mut used);
    assert_eq!(
        m.count(&s, MAX, &p, &rk(M1), Some(&mut av), &mut used),
        Ok(2)
    );
    m.add(&s, MAX, &p, &key(L_GLOB), 1, Some(&mut av), &mut used);
    assert!(m
        .count(&s, MAX, &p, &rk(M1), Some(&mut av), &mut used)
        .is_err());
    // A leveled list or a weapon as GetItemCount's argument.
    assert!(m
        .count(&s, MAX, &p, &rk(L_ONE), Some(&mut av), &mut used)
        .is_err());
}

#[test]
fn actors_hold_their_entries_and_wear_their_outfit_templates_stay_open() {
    let s = store();
    let mut used = Used::new();
    let mut av = levels(1);
    let n = Holder::Ref(key(A_N1));
    let mut m = model(None);
    // N1 is at its ACBS level 3: the level list gives M1 (level 1 only).
    assert_eq!(
        m.count(&s, MAX, &n, &rk(M2), Some(&mut av), &mut used),
        Ok(1)
    );
    assert_eq!(
        m.count(&s, MAX, &n, &rk(M1), Some(&mut av), &mut used),
        Ok(1)
    );
    assert_eq!(
        m.count(&s, MAX, &n, &rk(A1), Some(&mut av), &mut used),
        Ok(1)
    );
    assert!(used.contains(rules::INVENTORY_OUTFIT));
    assert_eq!(
        m.is_worn(&s, MAX, &n, &rk(A1), Some(&mut av), &mut used),
        Ok(true)
    );
    assert_eq!(
        m.is_worn(&s, MAX, &n, &rk(K1), Some(&mut av), &mut used),
        Ok(false)
    );
    assert!(
        m.is_worn(&s, MAX, &n, &rk(M2), Some(&mut av), &mut used)
            .is_err(),
        "held beyond the outfit: open"
    );
    // A2 shares a slot bit with A1: putting it on takes A1 off.
    m.equip(&s, MAX, &n, &key(A2), Some(&mut av), &mut used);
    assert_eq!(
        m.is_worn(&s, MAX, &n, &rk(A1), Some(&mut av), &mut used)
            .ok(),
        None
    );
    assert_eq!(
        m.is_worn(&s, MAX, &n, &rk(A2), Some(&mut av), &mut used),
        Ok(true)
    );
    assert_eq!(
        m.count(&s, MAX, &n, &rk(A2), Some(&mut av), &mut used),
        Ok(1)
    );
    m.unequip(&s, MAX, &n, &rk(A2), Some(&mut av), &mut used);
    assert!(m
        .is_worn(&s, MAX, &n, &rk(A2), Some(&mut av), &mut used)
        .is_err());
    // Removing what is worn takes it off.
    assert_eq!(
        m.remove(&s, MAX, &n, &rk(A2), 5, Some(&mut av), &mut used),
        Ok(1)
    );
    assert_eq!(
        m.is_worn(&s, MAX, &n, &rk(A2), Some(&mut av), &mut used),
        Ok(false)
    );
    // Templated, a placed object with no inventory, the player's base.
    assert_eq!(
        m.count(
            &s,
            MAX,
            &Holder::Ref(key(A_NT)),
            &rk(M1),
            Some(&mut av),
            &mut used
        ),
        Err(invstore::TEMPLATED)
    );
    assert!(m
        .count(
            &s,
            MAX,
            &Holder::Ref(key(R_S)),
            &rk(M1),
            Some(&mut av),
            &mut used
        )
        .is_err());
    assert_eq!(
        m.count(&s, MAX, &Holder::Player, &rk(A1), Some(&mut av), &mut used),
        Ok(1)
    );
    // RemoveAllItems moves what is known to the other holder.
    let c = Holder::Ref(key(R_C1));
    m.remove_all(&s, MAX, &n, Some(&c), Some(&mut av), &mut used);
    assert_eq!(
        m.count(&s, MAX, &n, &rk(M2), Some(&mut av), &mut used),
        Ok(0)
    );
    assert!(
        m.count(&s, MAX, &c, &rk(M2), Some(&mut av), &mut used)
            .is_err(),
        "the pick is still open there"
    );
    assert_eq!(
        m.count(&s, MAX, &c, &rk(M1), Some(&mut av), &mut used),
        Ok(6)
    );
}

#[test]
fn the_carried_weight_is_the_sum_of_the_records_weights_and_names_what_it_cannot_read() {
    let s = store();
    let mut used = Used::new();
    let mut av = levels(1);
    let p = Holder::Player;
    let mut m = model(None);
    // The outfit's A1 (3.0).
    assert_eq!(
        m.carried_weight(&s, MAX, &p, Some(&mut av), &mut used),
        Ok(3.0)
    );
    m.add(&s, MAX, &p, &key(M2), 2, Some(&mut av), &mut used);
    m.add(&s, MAX, &p, &key(P1), 4, Some(&mut av), &mut used);
    assert_eq!(
        m.carried_weight(&s, MAX, &p, Some(&mut av), &mut used),
        Ok(8.0)
    );
    assert!(used.contains(rules::INVENTORY_WEIGHT));
    m.add(&s, MAX, &p, &key(W1), 1, Some(&mut av), &mut used);
    assert!(m
        .carried_weight(&s, MAX, &p, Some(&mut av), &mut used)
        .is_err());
    let line = invstore::player_weight_line(&mut model(None), &mut av, &s, MAX);
    assert!(line.contains("carried weight 3"), "{line}");
    assert!(line.contains("not measured"));
}

fn ctda(function: u16, value: f32, p1: u32, run_on: u32, reference: u32) -> Ctda {
    Ctda {
        byte0: 0,
        unused: [0; 3],
        value: value.to_bits(),
        function,
        pad: [0; 2],
        param1: p1,
        param2: 0,
        run_on,
        reference,
        param3: -1,
    }
}

#[test]
fn function_47_answers_from_the_model_when_it_is_on() {
    let s = store();
    let cx = Context {
        order: s.order(),
        plugin: 0,
    };
    let mut off = StaticFacts::new_game(&s, MAX);
    let (t, _) = eval_one(&ctda(47, 1.0, M2, 2, A_N1), cx, "t", &mut off);
    assert!(matches!(t, Truth::Undetermined(_)));
    let mut f = StaticFacts::new_game(&s, MAX)
        .with_actor_values(levels(1))
        .with_items(model(None));
    let (t, used) = eval_one(&ctda(47, 1.0, M2, 2, A_N1), cx, "t", &mut f);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_47));
    let (t, _) = eval_one(&ctda(47, 2.0, M2, 2, A_N1), cx, "t", &mut f);
    assert_eq!(t, Truth::False);
    // The open pick of the container stays undetermined.
    let (t, _) = eval_one(&ctda(47, 1.0, K1, 2, R_C1), cx, "t", &mut f);
    assert!(matches!(t, Truth::Undetermined(_)));
}

fn call(script: &str, name: &str, receiver: Option<usize>, args: Vec<Val>) -> NativeCall {
    NativeCall {
        script: script.into(),
        name: name.into(),
        receiver: receiver.map(Val::Object),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: "none".into(),
    }
}

#[test]
fn the_natives_read_and_change_the_model_and_the_assumption_comes_first() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let obj = |w: &mut crate::World, id: u32, ty: &str| {
        crate::data::record_object(w, &s, &key(id), ty, &b).unwrap()
    };
    let chest = obj(w, R_C1, "objectreference");
    let npc = obj(w, A_N1, "actor");
    let placed = obj(w, R_M, "objectreference");
    let m1 = Val::Object(obj(w, M1, "form"));
    let m2 = Val::Object(obj(w, M2, "form"));
    let count = |w: &mut crate::World, o: usize, item: &Val| match runstate::native(
        &s,
        MAX,
        &call(
            "objectreference",
            "getitemcount",
            Some(o),
            vec![item.clone()],
        ),
        w,
    ) {
        Some(Reply::Value(Val::Int(n))) => Some(n),
        _ => None,
    };
    // Off: left to the other hosts.
    assert_eq!(count(w, chest, &m1), None);
    w.runstate.items = model(None);
    w.runstate.avs = levels(1);
    assert_eq!(count(w, chest, &m1), Some(5));
    // AddItem and RemoveItem (to the actor) change the model and are left
    // to the other hosts; their events wait.
    let add = call(
        "objectreference",
        "additem",
        Some(chest),
        vec![m1.clone(), Val::Int(2), Val::Bool(true)],
    );
    assert!(runstate::native(&s, MAX, &add, w).is_none());
    assert_eq!(count(w, chest, &m1), Some(7));
    let rem = call(
        "objectreference",
        "removeitem",
        Some(chest),
        vec![m1.clone(), Val::Int(10), Val::Bool(true), Val::Object(npc)],
    );
    assert!(runstate::native(&s, MAX, &rem, w).is_none());
    assert_eq!(count(w, chest, &m1), Some(0));
    assert_eq!(count(w, npc, &m1), Some(8));
    assert_eq!(
        w.runstate.item_changes.len(),
        3,
        "added, removed, added to the actor"
    );
    // IsEquipped, EquipItem.
    let a1 = Val::Object(obj(w, A1, "form"));
    let worn = |w: &mut crate::World, item: &Val| match runstate::native(
        &s,
        MAX,
        &call("actor", "isequipped", Some(npc), vec![item.clone()]),
        w,
    ) {
        Some(Reply::Value(Val::Bool(v))) => Some(v),
        _ => None,
    };
    assert_eq!(worn(w, &a1), Some(true));
    assert_eq!(worn(w, &m2), None, "held beyond the outfit");
    // A placed reference moved into the chest by AddItem: GetContainer.
    let get_c = call("objectreference", "getcontainer", Some(placed), vec![]);
    assert!(matches!(
        runstate::native(&s, MAX, &get_c, w),
        Some(Reply::Value(Val::None))
    ));
    let mv = call(
        "objectreference",
        "additem",
        Some(chest),
        vec![Val::Object(placed), Val::Int(1), Val::Bool(true)],
    );
    assert!(runstate::native(&s, MAX, &mv, w).is_none());
    assert!(
        matches!(runstate::native(&s, MAX, &get_c, w), Some(Reply::Value(Val::Object(o))) if o == chest)
    );
    assert_eq!(count(w, chest, &m1), Some(1));
    // An AddItem on an undetermined holder opens the item for every one.
    let lost = call(
        "objectreference",
        "additem",
        None,
        vec![m2.clone(), Val::Int(1), Val::Bool(true)],
    );
    assert!(runstate::native(&s, MAX, &lost, w).is_none());
    assert_eq!(count(w, npc, &m2), None);
    // The caller's assumption answers before the model.
    w.runstate.item_counts.insert((rk(R_C1), rk(M1)), 9);
    assert_eq!(count(w, chest, &m1), Some(9));
    for k in [
        "item counts\tanswered from the caller's assumption",
        "items\tGetItemCount answered from the model",
        "items\tAddItem followed",
        "items\tRemoveItem followed",
        "items\tIsEquipped answered from the model",
        "items\tGetContainer answered from the model",
    ] {
        assert!(w.runstate.counts.contains_key(k), "{k}");
    }
}

#[test]
fn every_inventory_rule_is_registered_pending() {
    for r in [
        rules::INVENTORY_START,
        rules::INVENTORY_OUTFIT,
        rules::INVENTORY_LEVELED,
        rules::INVENTORY_DRAW_SEEDED,
        rules::INVENTORY_NATIVES,
        rules::INVENTORY_EQUIP,
        rules::INVENTORY_EVENTS,
        rules::INVENTORY_WEIGHT,
        rules::INVENTORY_SET_BY_CALLER,
        rules::COND_FN_47,
    ] {
        assert!(rules::ALL.contains(&r), "{r}");
        assert_eq!(rules::status(r), Some("pending"), "{r}");
    }
}
