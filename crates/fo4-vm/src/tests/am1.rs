//! AM1's readings of the inventory model (results/am1-windows-2026-12-06.json;
//! `spec/items.md`, AM1) over a synthetic plugin (no game data): the ammo a
//! weapon brings from its ammunition list (`--item-weapon-ammo-list`), the
//! cases AM1 left pending, LVLM's first-gave within AM1's scope
//! (`--item-list-max-count-first-gave`) and the first-forms fit, found
//! after the data. The ranges mirror AM1's cases: a list of 5 to 9 rounds
//! gave 5 to 9 a direct gift and 10 to 18 a listed weapon; entries with
//! byte 10 155 gave in every draw.
use super::it1::{cnto, vw, w};
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder},
    invstore::{self, Inventories, MaxCountOpen, Readings, Used},
    rules,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::typed::Store;
use std::collections::BTreeSet;

/// The ammo an ammunition list gives, and a weapon's own (DNAM) ammo.
const AK: u32 = 0xB00;
const AD: u32 = 0xB01;
/// Misc items.
const X1: u32 = 0xB02;
const X2: u32 = 0xB03;
const X3: u32 = 0xB04;
const X4: u32 = 0xB05;
const X5: u32 = 0xB06;
/// Ammunition lists: flags 3, one entry of 5 to 9 of AK; flags 3, entries
/// of 3 to 7 of AK with byte 10 155; flags 4 (use-all alone), 40 of AK.
const L_AMMO: u32 = 0xB10;
const L_AMMO_155: u32 = 0xB11;
const L_AMMO_UA: u32 = 0xB12;
/// Weapons: templated with LNAM L_AMMO and DNAM AD; templated without
/// LNAM; untemplated with the use-all list; untemplated with L_AMMO;
/// templated with L_AMMO_155; templated with the use-all list.
const W_A: u32 = 0xB20;
const W_N: u32 = 0xB21;
const W_UA: u32 = 0xB22;
const W_UT: u32 = 0xB23;
const W_155: u32 = 0xB24;
const W_TA: u32 = 0xB25;
/// Lists of one weapon: W_A; W_A of count 2; W_N.
const L_W: u32 = 0xB30;
const L_W2: u32 = 0xB31;
const L_WN: u32 = 0xB32;
/// A pick-one list of X2, X3 or X5 (three entries: chosen when the declared
/// source's pick between two entries alternated with the draw's number,
/// before `seeded-draws`); one of X1 or X2.
const L_PICK: u32 = 0xB33;
const L_PICK12: u32 = 0xB34;
/// Use-all LVLM lists: M1 over X1 (50), X2 (50), X3; M2 over X1 (50), X4
/// (50), L_PICK x3; M2 over X1 (50), X1 (50), X2; M2 over X1 (50), X2
/// (50), L_PICK12; M1 over W_A (50), X1.
const L_M_SINGLE: u32 = 0xB40;
const L_M_NESTED: u32 = 0xB41;
const L_M_SHARED: u32 = 0xB42;
const L_M_LAST: u32 = 0xB43;
const L_M_WEAP: u32 = 0xB44;
/// Containers holding W_A directly and by L_W.
const C_DIRECT: u32 = 0xB50;
const C_LISTED: u32 = 0xB51;
const RACE: u32 = 0xB60;
const PB: u32 = 0xB61;
/// Actor bases holding W_A directly, by L_W, and by an outfit.
const N_DIRECT: u32 = 0xB62;
const N_LISTED: u32 = 0xB63;
const N_OUTFIT: u32 = 0xB64;
const OUTFIT: u32 = 0xB65;
const CELL: u32 = 0xB70;
const R_CD: u32 = 0xB71;
const R_CL: u32 = 0xB72;
const A_D: u32 = 0xB73;
const A_L: u32 = 0xB74;
const A_O: u32 = 0xB75;

const MAX: u64 = 1 << 24;

fn lvlo(item: u32, count: u16, byte10: u8) -> Vec<u8> {
    let mut d = 1u16.to_le_bytes().to_vec();
    d.extend([0, 0]);
    d.extend(w(item));
    d.extend(count.to_le_bytes());
    d.extend([byte10, 0]);
    sub(b"LVLO", &d)
}

fn lvli(id: u32, lvlm: u8, flags: u8, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut d = sub(b"EDID", b"L\0");
    d.extend(sub(b"LVLD", &[0]));
    d.extend(sub(b"LVLM", &[lvlm]));
    d.extend(sub(b"LVLF", &[flags]));
    d.extend(sub(b"LLCT", &[entries.len() as u8]));
    for e in entries {
        d.extend(e);
    }
    record(b"LVLI", id, &d)
}

fn weap(id: u32, templated: bool, lnam: Option<u32>) -> Vec<u8> {
    let mut d = sub(b"EDID", b"W\0");
    if templated {
        d.extend(sub(b"OBTE", &w(1)));
    }
    if let Some(l) = lnam {
        d.extend(sub(b"LNAM", &w(l)));
    }
    let mut dnam = w(AD);
    dnam.extend([0u8; 128]);
    d.extend(sub(b"DNAM", &dnam));
    record(b"WEAP", id, &d)
}

fn store() -> Store {
    let ammo = [
        record(b"AMMO", AK, &[sub(b"EDID", b"B\0"), vw(1, 0.0, 0)].concat()),
        record(b"AMMO", AD, &[sub(b"EDID", b"B\0"), vw(1, 0.0, 0)].concat()),
    ]
    .concat();
    let misc: Vec<u8> = [X1, X2, X3, X4, X5]
        .iter()
        .flat_map(|i| record(b"MISC", *i, &[sub(b"EDID", b"M\0"), vw(1, 1.0, 0)].concat()))
        .collect();
    let weaps = [
        weap(W_A, true, Some(L_AMMO)),
        weap(W_N, true, None),
        weap(W_UA, false, Some(L_AMMO_UA)),
        weap(W_UT, false, Some(L_AMMO)),
        weap(W_155, true, Some(L_AMMO_155)),
        weap(W_TA, true, Some(L_AMMO_UA)),
    ]
    .concat();
    let five: Vec<Vec<u8>> = (5..=9).map(|n| lvlo(AK, n, 0)).collect();
    let five_155: Vec<Vec<u8>> = (3..=7).map(|n| lvlo(AK, n, 155)).collect();
    let lists = [
        lvli(L_AMMO, 0, 3, &five),
        lvli(L_AMMO_155, 0, 3, &five_155),
        lvli(L_AMMO_UA, 0, 4, &[lvlo(AK, 40, 0)]),
        lvli(L_W, 0, 0, &[lvlo(W_A, 1, 0)]),
        lvli(L_W2, 0, 0, &[lvlo(W_A, 2, 0)]),
        lvli(L_WN, 0, 0, &[lvlo(W_N, 1, 0)]),
        lvli(
            L_PICK,
            0,
            0,
            &[lvlo(X2, 1, 0), lvlo(X3, 1, 0), lvlo(X5, 1, 0)],
        ),
        lvli(L_PICK12, 0, 0, &[lvlo(X1, 1, 0), lvlo(X2, 1, 0)]),
        lvli(
            L_M_SINGLE,
            1,
            4,
            &[lvlo(X1, 1, 50), lvlo(X2, 1, 50), lvlo(X3, 1, 0)],
        ),
        lvli(
            L_M_NESTED,
            2,
            4,
            &[lvlo(X1, 1, 50), lvlo(X4, 1, 50), lvlo(L_PICK, 3, 0)],
        ),
        lvli(
            L_M_SHARED,
            2,
            4,
            &[lvlo(X1, 1, 50), lvlo(X1, 1, 50), lvlo(X2, 1, 0)],
        ),
        lvli(
            L_M_LAST,
            2,
            4,
            &[lvlo(X1, 1, 50), lvlo(X2, 1, 50), lvlo(L_PICK12, 1, 0)],
        ),
        lvli(L_M_WEAP, 1, 4, &[lvlo(W_A, 1, 50), lvlo(X1, 1, 0)]),
    ]
    .concat();
    let cont = [
        record(
            b"CONT",
            C_DIRECT,
            &[sub(b"EDID", b"C\0"), cnto(W_A, 1)].concat(),
        ),
        record(
            b"CONT",
            C_LISTED,
            &[sub(b"EDID", b"C\0"), cnto(L_W, 1)].concat(),
        ),
    ]
    .concat();
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let otft = record(b"OTFT", OUTFIT, &sub(b"INAM", &w(W_A)));
    let acbs = {
        let mut d = 0u32.to_le_bytes().to_vec();
        d.extend(0u16.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend([0u8; 12]);
        sub(b"ACBS", &d)
    };
    let npc = |id: u32, items: &[Vec<u8>]| {
        let mut d = [sub(b"EDID", b"N\0"), acbs.clone(), sub(b"RNAM", &w(RACE))].concat();
        for i in items {
            d.extend(i);
        }
        record(b"NPC_", id, &d)
    };
    let npcs = [
        npc(PB, &[]),
        npc(N_DIRECT, &[cnto(W_A, 1)]),
        npc(N_LISTED, &[cnto(L_W, 1)]),
        npc(N_OUTFIT, &[sub(b"DOFT", &w(OUTFIT))]),
    ]
    .concat();
    let refs = [
        record(b"REFR", R_CD, &sub(b"NAME", &w(C_DIRECT))),
        record(b"REFR", R_CL, &sub(b"NAME", &w(C_LISTED))),
        record(b"ACHR", A_D, &sub(b"NAME", &w(N_DIRECT))),
        record(b"ACHR", A_L, &sub(b"NAME", &w(N_LISTED))),
        record(b"ACHR", A_O, &sub(b"NAME", &w(N_OUTFIT))),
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
    hedr.extend(0xB90u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    for (sig, data) in [
        (*b"MISC", misc),
        (*b"AMMO", ammo),
        (*b"WEAP", weaps),
        (*b"LVLI", lists),
        (*b"CONT", cont),
        (*b"RACE", race),
        (*b"OTFT", otft),
        (*b"NPC_", npcs),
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

fn avs() -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    a.player_base = Some(key(PB));
    a.player_level = Some(1);
    a
}

fn model(seed: Option<u64>, readings: Readings) -> Inventories {
    let mut i = Inventories::default();
    i.on = true;
    i.seed = seed;
    i.player_base = Some(key(PB));
    i.max = MAX;
    i.readings = readings;
    i
}

/// The list readings the measured preset turns on, with AM1's two.
fn measured() -> Readings {
    Readings {
        entry_chance: true,
        list_global: true,
        max_count: true,
        fields_no_effect: true,
        ammo_list: true,
        max_count_first_gave: true,
        ..Readings::default()
    }
}

fn count(
    s: &Store,
    m: &mut Inventories,
    who: &Holder,
    item: u32,
    used: &mut Used,
) -> Result<i64, &'static str> {
    let mut a = avs();
    m.count(s, MAX, who, &rk(item), Some(&mut a), used)
}

/// Adds `n` of `item` to `who` (its start read first) and returns the
/// counts of `items`.
fn add(
    s: &Store,
    m: &mut Inventories,
    who: &Holder,
    item: u32,
    n: i64,
    items: &[u32],
    used: &mut Used,
) -> Vec<Result<i64, &'static str>> {
    let mut a = avs();
    m.add(s, MAX, who, &key(item), n, Some(&mut a), used);
    items.iter().map(|i| count(s, m, who, *i, used)).collect()
}

fn container() -> Holder {
    // A placed container whose base holds a weapon: its start is read
    // first, so the gifts' ammo is the count less the start's.
    Holder::Ref(key(R_CD))
}

/// The ammo `n` gifts of `item` bring, over seeds 0..`seeds`, to a
/// container (less its start), the player or an actor.
fn gifts(who: &Holder, item: u32, n: i64, seeds: u64, used: &mut Used) -> BTreeSet<i64> {
    let s = store();
    let mut seen = BTreeSet::new();
    for seed in 0..seeds {
        let mut m = model(Some(seed), measured());
        let start = count(&s, &mut m, who, AK, used).unwrap();
        let got = add(&s, &mut m, who, item, n, &[AK, AD], used);
        assert_eq!(got[1], Ok(0), "the weapon's own (DNAM) ammo never comes");
        seen.insert(got[0].unwrap() - start);
    }
    seen
}

#[test]
fn the_switches_are_taken_and_first_gave_needs_the_max_count() {
    let mut a: Vec<String> = [
        "--item-weapon-ammo-list",
        "--item-list-max-count",
        "--item-list-max-count-first-gave",
        "--item-list-max-count-open",
        "first-forms",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let r = Readings::take(&mut a).unwrap();
    assert!(a.is_empty());
    assert!(r.ammo_list && r.max_count && r.max_count_first_gave);
    assert_eq!(r.max_count_open, Some(MaxCountOpen::FirstForms));
    assert_eq!(r.words(), 5);
    assert_eq!(r.census_lines().len(), 4);
    assert!(r.census_lines()[3].contains("fitted after AM1"));
    let mut a = vec!["--item-list-max-count-first-gave".to_string()];
    assert!(Readings::take(&mut a).is_err());
}

#[test]
fn with_the_switch_off_a_weapon_brings_no_ammo() {
    let s = store();
    let mut used = Used::new();
    let mut m = model(Some(1), Readings::default());
    let got = add(
        &s,
        &mut m,
        &Holder::Player,
        W_A,
        1,
        &[W_A, AK, AD],
        &mut used,
    );
    assert_eq!(got, vec![Ok(1), Ok(0), Ok(0)]);
    assert!(!used.contains(rules::INVENTORY_WEAPON_AMMO_LIST_AM1));
}

#[test]
fn a_direct_gift_brings_one_draw_of_the_list_in_the_lists_kind() {
    // AM1 direct_1, direct_5, direct_6: 5 to 9 a gift, the list's kind,
    // never the weapon's own (k=1; the own-kind models impossible).
    let mut used = Used::new();
    let seen = gifts(&container(), W_A, 1, 120, &mut used);
    assert_eq!(seen, (5..=9).collect());
    assert!(used.contains(rules::INVENTORY_WEAPON_AMMO_LIST_AM1));
    assert!(used.contains(rules::INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1));
    assert!(!used.contains(rules::INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1));
    // AM1 give_1 to give_3: to the player and to a placed actor, one draw.
    assert_eq!(
        gifts(&Holder::Player, W_A, 1, 120, &mut used),
        (5..=9).collect()
    );
    assert_eq!(
        gifts(&Holder::Ref(key(A_L)), W_A, 1, 120, &mut used),
        (5..=9).collect()
    );
    // AM1 direct_2: a gift of 2 brings two independent draws, 10 to 18
    // (not one draw counted twice: odd counts come).
    let two = gifts(&container(), W_A, 2, 200, &mut used);
    assert!(two.iter().all(|n| (10..=18).contains(n)), "{two:?}");
    assert!(two.iter().any(|n| n % 2 == 1), "{two:?}");
}

#[test]
fn a_listed_weapon_brings_two_independent_draws() {
    // AM1 listed_1 to listed_4: 10 to 18 a draw of a single-weapon list.
    let mut used = Used::new();
    let seen = gifts(&Holder::Player, L_W, 1, 200, &mut used);
    assert!(seen.iter().all(|n| (10..=18).contains(n)), "{seen:?}");
    assert!(seen.len() >= 7, "{seen:?}");
    assert!(seen.iter().any(|n| n % 2 == 1), "{seen:?}");
    assert!(used.contains(rules::INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1));
    // A list entry of two of a weapon: not measured, its list's forms open.
    let s = store();
    let mut m = model(Some(1), measured());
    let got = add(&s, &mut m, &Holder::Player, L_W2, 1, &[W_A, AK], &mut used);
    assert_eq!(got, vec![Ok(2), Err(invstore::AMMO_LISTED_COUNT)]);
}

#[test]
fn starts_a_containers_own_weapon_one_draw_a_listed_one_two_an_actors_own_open() {
    let s = store();
    let mut used = Used::new();
    let (mut direct, mut listed, mut actor_listed) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for seed in 0..150 {
        let mut m = model(Some(seed), measured());
        // AM1 start_5: a container whose record holds the weapon, one draw.
        direct.insert(count(&s, &mut m, &Holder::Ref(key(R_CD)), AK, &mut used).unwrap());
        // AM1 start_6: by a list, two draws.
        listed.insert(count(&s, &mut m, &Holder::Ref(key(R_CL)), AK, &mut used).unwrap());
        // AM1 start_3, start_4: an actor's record by a list, two draws.
        actor_listed.insert(count(&s, &mut m, &Holder::Ref(key(A_L)), AK, &mut used).unwrap());
    }
    assert_eq!(direct, (5..=9).collect());
    for seen in [&listed, &actor_listed] {
        assert!(seen.iter().all(|n| (10..=18).contains(n)), "{seen:?}");
        assert!(seen.iter().any(|n| n % 2 == 1), "{seen:?}");
    }
    // AM1 start_1, start_2: an actor's own weapon fits one draw poorly
    // (pending): its list's forms are open; the weapon is held.
    let mut m = model(Some(1), measured());
    let a = Holder::Ref(key(A_D));
    assert_eq!(count(&s, &mut m, &a, W_A, &mut used), Ok(1));
    assert_eq!(
        count(&s, &mut m, &a, AK, &mut used),
        Err(invstore::AMMO_ACTOR_OWN)
    );
    assert_eq!(count(&s, &mut m, &a, AD, &mut used), Ok(0));
    assert!(used.contains(rules::INVENTORY_WEAPON_AMMO_ACTOR_OWN));
    // A weapon an outfit gives: not measured.
    let o = Holder::Ref(key(A_O));
    assert_eq!(
        count(&s, &mut m, &o, AK, &mut used),
        Err(invstore::AMMO_OUTFIT)
    );
    // A gift to that actor after its start is a direct gift: one draw.
    let before = count(&s, &mut m, &Holder::Ref(key(A_L)), AK, &mut used).unwrap();
    let got = add(&s, &mut m, &Holder::Ref(key(A_L)), W_A, 1, &[AK], &mut used);
    assert!((5..=9).contains(&(got[0].unwrap() - before)));
}

#[test]
fn no_list_no_ammo_byte_10_above_100_ignored_and_the_pending_weapons_open() {
    let s = store();
    let mut used = Used::new();
    // AM1 direct_9, direct_10, listed_5: no LNAM, no ammo.
    for item in [W_N, L_WN] {
        let mut m = model(Some(1), measured());
        let got = add(
            &s,
            &mut m,
            &Holder::Player,
            item,
            1,
            &[W_N, AK, AD],
            &mut used,
        );
        assert_eq!(got, vec![Ok(1), Ok(0), Ok(0)], "{item:x}");
    }
    // AM1 direct_8: entries with byte 10 155 gave in every draw, 3 to 7.
    let seen = gifts(&Holder::Player, W_155, 1, 120, &mut used);
    assert_eq!(seen, (3..=7).collect());
    // AM1 direct_7 (untemplated, use-all list alone: none in 200): the two
    // causes are not separable, so each opens the list's forms.
    for wp in [W_UA, W_UT, W_TA] {
        let mut m = model(Some(1), measured());
        let got = add(&s, &mut m, &Holder::Player, wp, 1, &[wp, AK, AD], &mut used);
        assert_eq!(
            got,
            vec![Ok(1), Err(invstore::AMMO_USE_ALL), Ok(0)],
            "{wp:x}"
        );
    }
    assert!(used.contains(rules::INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED));
}

#[test]
fn first_gave_holds_on_single_form_lists_and_leaves_the_others_open() {
    let s = store();
    let mut used = Used::new();
    // AM1 lvlm_3 (M1, single items): the first entry that gave.
    let mut firsts = BTreeSet::new();
    for seed in 0..60 {
        let mut m = model(Some(seed), measured());
        let got = add(
            &s,
            &mut m,
            &Holder::Player,
            L_M_SINGLE,
            1,
            &[X1, X2, X3],
            &mut used,
        );
        let got: Vec<i64> = got.into_iter().map(Result::unwrap).collect();
        assert_eq!(got.iter().sum::<i64>(), 1, "{got:?}");
        firsts.insert(got.iter().position(|n| *n == 1).unwrap());
    }
    assert_eq!(firsts, [0, 1, 2].into());
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_FIRST_GAVE_AM1));
    // AM1 lvlm_4 (C1's list): the last entry may share a form.
    for seed in 0..30 {
        let mut m = model(Some(seed), measured());
        let got = add(
            &s,
            &mut m,
            &Holder::Player,
            L_M_LAST,
            1,
            &[X1, X2],
            &mut used,
        );
        let got: Vec<i64> = got.into_iter().map(Result::unwrap).collect();
        assert!(got.iter().sum::<i64>() <= 2, "{got:?}");
    }
    // Outside the scope (a nested entry of count 3, AM1 lvlm_1 and lvlm_2;
    // a form two earlier entries share; a weapon) the list stays open.
    for list in [L_M_NESTED, L_M_SHARED, L_M_WEAP] {
        let mut m = model(Some(1), measured());
        let got = add(&s, &mut m, &Holder::Player, list, 1, &[X1], &mut used);
        assert_eq!(got, vec![Err(invstore::LVLM_OPEN)], "{list:x}");
    }
    // Without the switch, every such list is open as before.
    let r = Readings {
        max_count_first_gave: false,
        ..measured()
    };
    let mut m = model(Some(1), r);
    let got = add(&s, &mut m, &Holder::Player, L_M_SINGLE, 1, &[X1], &mut used);
    assert_eq!(got, vec![Err(invstore::LVLM_OPEN)]);
}

#[test]
fn first_forms_caps_distinct_forms_and_stays_pending() {
    // AM1's fit after the data (lvlm_1, lvlm_2): with one place left the
    // nested entry of count 3 gives one form, 1 to 3 of it.
    let s = store();
    let mut used = Used::new();
    let r = Readings {
        max_count_open: Some(MaxCountOpen::FirstForms),
        ..measured()
    };
    let mut one_left = BTreeSet::new();
    for seed in 0..200 {
        let mut m = model(Some(seed), r);
        let got = add(
            &s,
            &mut m,
            &Holder::Player,
            L_M_NESTED,
            1,
            &[X1, X4, X2, X3, X5],
            &mut used,
        );
        let got: Vec<i64> = got.into_iter().map(Result::unwrap).collect();
        let forms = got.iter().filter(|n| **n > 0).count();
        assert!((1..=2).contains(&forms), "{got:?}");
        if got[0] + got[1] == 1 {
            assert_eq!(forms, 2, "{got:?}");
            one_left.insert(got[2] + got[3] + got[4]);
        }
        if got[0] + got[1] == 2 {
            assert_eq!(got[2] + got[3] + got[4], 0, "later entries are not reached");
        }
    }
    assert_eq!(one_left, [1, 2, 3].into());
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_FIRST_FORMS));
    assert!(rules::ALL.contains(&rules::INVENTORY_MAX_COUNT_FIRST_FORMS));
    assert_eq!(
        rules::status(rules::INVENTORY_MAX_COUNT_FIRST_FORMS),
        Some("pending")
    );
    // A weapon in such a list leaves it open when the weapon's entry gave.
    let mut open = 0;
    for seed in 0..20 {
        let mut m = model(Some(seed), r);
        match add(&s, &mut m, &Holder::Player, L_M_WEAP, 1, &[X1], &mut used)[0] {
            Ok(n) => assert_eq!(n, 1),
            Err(why) => {
                assert!(why.contains("first-forms"), "{why}");
                open += 1;
            }
        }
    }
    assert!(open > 0);
}

#[test]
fn the_am1_rules_are_supported_and_the_refuted_and_pending_ones_named() {
    for r in rules::MEASURED_AM1 {
        assert!(rules::MEASURED.contains(&r), "{r}");
        assert!(!rules::ALL.contains(&r), "{r}");
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r} has no row"));
        let cols: Vec<&str> = row.split('\t').collect();
        assert!(matches!(cols[5], "supported" | "observed"), "{r}");
        assert!(cols[6].contains("am1-windows-2026-12-06.json"), "{r}");
        assert!(cols[6].contains("Not tested"), "{r}");
    }
    for r in [
        rules::INVENTORY_LISTED_WEAPON_AMMO,
        rules::INVENTORY_WEAPON_OWN_AMMO_C1,
        rules::INVENTORY_MAX_COUNT_PICK_FIRST,
        rules::INVENTORY_MAX_COUNT_CAP_AFTER,
        rules::INVENTORY_MAX_COUNT_FIRST_GAVE,
    ] {
        assert_eq!(rules::status(r), Some("refuted"), "{r}");
        assert!(!rules::ALL.contains(&r) && !rules::MEASURED.contains(&r));
    }
    for r in [
        rules::INVENTORY_WEAPON_AMMO_ACTOR_OWN,
        rules::INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED,
        rules::INVENTORY_MAX_COUNT_FIRST_FORMS,
        rules::INVENTORY_WEAPON_AMMO_TWO_DRAWS,
    ] {
        assert_eq!(rules::status(r), Some("pending"), "{r}");
        assert!(rules::ALL.contains(&r), "{r}");
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap();
        assert!(row.to_lowercase().contains("after the data"), "{r}");
    }
    // IT1's list-global rule stands, now with AM1's run-time values.
    let row = rules::REGISTRY
        .lines()
        .find(|l| l.split('\t').next() == Some(rules::INVENTORY_LIST_GLOBAL))
        .unwrap();
    assert!(row.contains("103 of 200") && row.contains("\tsupported\t"));
}
