//! IT1's readings of the inventory model (`crate::invstore::Readings`,
//! `spec/items.md`, IT1) over a synthetic plugin (no game data): each
//! measured rule with its boundaries, the two pending LVLM variants, the
//! pending `EquipItem` timing and over-encumbrance.
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder, Role},
    invstore::{self, Inventories, MaxCountOpen, Readings, Used},
    invstore_run, rules,
    runstate::RunState,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::typed::Store;

pub(super) const M1: u32 = 0xA00;
pub(super) const M2: u32 = 0xA01;
pub(super) const K1: u32 = 0xA02;
pub(super) const P1: u32 = 0xA03;
pub(super) const A1: u32 = 0xA04;
pub(super) const A2: u32 = 0xA05;
pub(super) const W1: u32 = 0xA06;
pub(super) const AM: u32 = 0xA07;
/// A misc item of weight 1.
pub(super) const ONE: u32 = 0xA08;
/// One entry of M1 whose byte 10 is 50, 100 and 101.
pub(super) const L_E50: u32 = 0xA10;
pub(super) const L_E100: u32 = 0xA11;
pub(super) const L_E101: u32 = 0xA12;
/// LVLD 0 with a global of 100; LVLD 100 with a global of 0.
pub(super) const L_G100: u32 = 0xA13;
pub(super) const L_G0: u32 = 0xA14;
pub(super) const G100: u32 = 0xA15;
pub(super) const G0: u32 = 0xA16;
/// Use-all, LVLM 3, six items.
pub(super) const L_MAX: u32 = 0xA17;
/// LVLM 1 without use-all.
pub(super) const L_MAX_PICK: u32 = 0xA18;
/// Use-all, LVLM 1: the list L_E50 (may give nothing) and M2.
pub(super) const L_MAXN: u32 = 0xA19;
/// LLKC and ONAM; LVSG.
pub(super) const L_KW: u32 = 0xA1A;
pub(super) const L_SG: u32 = 0xA1B;
/// One weapon.
pub(super) const L_WP: u32 = 0xA1C;
pub(super) const RACE: u32 = 0xA30;
pub(super) const PB: u32 = 0xA31;
pub(super) const N1: u32 = 0xA32;
/// Templated bases: template flags 0x81, 0x181 and 0.
pub(super) const NT_OWN: u32 = 0xA33;
pub(super) const NT_INV: u32 = 0xA34;
pub(super) const NT_ZERO: u32 = 0xA35;
pub(super) const C_FIX: u32 = 0xA40;
pub(super) const CELL: u32 = 0xA50;
pub(super) const R_FIX: u32 = 0xA51;
pub(super) const A_OWN: u32 = 0xA52;
pub(super) const A_INV: u32 = 0xA53;
pub(super) const A_ZERO: u32 = 0xA54;
/// The carry weight's actor value (no record: the tests set its base).
pub(super) const CW: u32 = 0xA60;
/// A weapon whose DNAM names AM; one with a template (OBTE) naming AM2.
pub(super) const W_GUN: u32 = 0xA70;
pub(super) const W_TPL: u32 = 0xA71;
pub(super) const AM2: u32 = 0xA72;
/// One W_GUN; use-all, LVLM 1: the list L_GUN and M2.
pub(super) const L_GUN: u32 = 0xA73;
pub(super) const L_GUNM: u32 = 0xA74;
/// A container holding W_GUN, and its placed reference.
pub(super) const C_GUN: u32 = 0xA75;
pub(super) const R_GUN: u32 = 0xA76;

pub(super) const MAX: u64 = 1 << 24;

pub(super) fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
pub(super) fn vw(value: i32, weight: f32, extra: usize) -> Vec<u8> {
    let mut d = value.to_le_bytes().to_vec();
    d.extend(weight.to_le_bytes());
    d.extend(vec![0u8; extra]);
    sub(b"DATA", &d)
}
pub(super) fn cnto(item: u32, n: i32) -> Vec<u8> {
    let mut d = w(item);
    d.extend(n.to_le_bytes());
    sub(b"CNTO", &d)
}
pub(super) fn lvlo(item: u32, byte10: u8) -> Vec<u8> {
    let mut d = 1u16.to_le_bytes().to_vec();
    d.extend([0, 0]);
    d.extend(w(item));
    d.extend(1u16.to_le_bytes());
    d.extend([byte10, 0]);
    sub(b"LVLO", &d)
}
pub(super) fn lvli(
    id: u32,
    none: u8,
    lvlm: u8,
    flags: u8,
    entries: &[Vec<u8>],
    extra: &[u8],
) -> Vec<u8> {
    let mut d = sub(b"EDID", b"L\0");
    d.extend(sub(b"LVLD", &[none]));
    d.extend(sub(b"LVLM", &[lvlm]));
    d.extend(sub(b"LVLF", &[flags]));
    d.extend(extra);
    d.extend(sub(b"LLCT", &[entries.len() as u8]));
    for e in entries {
        d.extend(e);
    }
    record(b"LVLI", id, &d)
}
/// ACBS with level 1 and the template flags.
fn acbs(template_flags: u16) -> Vec<u8> {
    let mut d = 0u32.to_le_bytes().to_vec();
    d.extend(0u16.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend([0u8; 6]);
    d.extend(template_flags.to_le_bytes());
    d.extend([0u8; 4]);
    sub(b"ACBS", &d)
}
fn glob(id: u32, v: f32) -> Vec<u8> {
    record(
        b"GLOB",
        id,
        &[sub(b"EDID", b"G\0"), sub(b"FLTV", &v.to_le_bytes())].concat(),
    )
}

pub(super) fn store() -> Store {
    let misc = [
        record(b"MISC", M1, &[sub(b"EDID", b"M\0"), vw(5, 0.5, 0)].concat()),
        record(b"MISC", M2, &[sub(b"EDID", b"M\0"), vw(1, 2.0, 0)].concat()),
        record(
            b"MISC",
            ONE,
            &[sub(b"EDID", b"O\0"), vw(3, 1.0, 0)].concat(),
        ),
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
    let mut gun = w(AM);
    gun.extend([0u8; 128]);
    let mut tpl = w(AM2);
    tpl.extend([0u8; 128]);
    let weap = [
        weap,
        record(
            b"WEAP",
            W_GUN,
            &[sub(b"EDID", b"W\0"), sub(b"DNAM", &gun)].concat(),
        ),
        record(
            b"WEAP",
            W_TPL,
            &[
                sub(b"EDID", b"W\0"),
                sub(b"OBTE", &w(0)),
                sub(b"DNAM", &tpl),
            ]
            .concat(),
        ),
    ]
    .concat();
    let ammo = [
        record(b"AMMO", AM, &[sub(b"EDID", b"B\0"), vw(1, 0.0, 0)].concat()),
        record(
            b"AMMO",
            AM2,
            &[sub(b"EDID", b"B\0"), vw(1, 0.0, 0)].concat(),
        ),
    ]
    .concat();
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
    let globs = [glob(G100, 100.0), glob(G0, 0.0)].concat();
    let six: Vec<Vec<u8>> = [M1, M2, K1, P1, A1, A2]
        .iter()
        .map(|i| lvlo(*i, 0))
        .collect();
    let lists = [
        lvli(L_E50, 0, 0, 0, &[lvlo(M1, 50)], &[]),
        lvli(L_E100, 0, 0, 0, &[lvlo(M1, 100)], &[]),
        lvli(L_E101, 0, 0, 0, &[lvlo(M1, 101)], &[]),
        lvli(L_G100, 0, 0, 0, &[lvlo(M1, 0)], &sub(b"LVLG", &w(G100))),
        lvli(L_G0, 100, 0, 0, &[lvlo(M1, 0)], &sub(b"LVLG", &w(G0))),
        lvli(L_MAX, 0, 3, 4, &six, &[]),
        lvli(L_MAX_PICK, 0, 1, 0, &[lvlo(M1, 0), lvlo(M2, 0)], &[]),
        lvli(L_MAXN, 0, 1, 4, &[lvlo(L_E50, 0), lvlo(M2, 0)], &[]),
        lvli(
            L_KW,
            0,
            0,
            0,
            &[lvlo(M1, 0)],
            &[sub(b"LLKC", &[0; 8]), sub(b"ONAM", b"N\0")].concat(),
        ),
        lvli(L_SG, 0, 0, 0, &[lvlo(M1, 0)], &sub(b"LVSG", &w(G100))),
        lvli(L_WP, 0, 0, 0, &[lvlo(W1, 0)], &[]),
        lvli(L_GUN, 0, 0, 0, &[lvlo(W_GUN, 0)], &[]),
        lvli(L_GUNM, 0, 1, 4, &[lvlo(L_GUN, 0), lvlo(M2, 0)], &[]),
    ]
    .concat();
    let cont = [
        record(
            b"CONT",
            C_FIX,
            &[sub(b"EDID", b"C\0"), cnto(M1, 3), cnto(A1, 1)].concat(),
        ),
        record(
            b"CONT",
            C_GUN,
            &[sub(b"EDID", b"C\0"), cnto(W_GUN, 1)].concat(),
        ),
    ]
    .concat();
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let npc = |id: u32, flags: u16, templated: bool, items: &[Vec<u8>]| {
        let mut d = [sub(b"EDID", b"N\0"), acbs(flags), sub(b"RNAM", &w(RACE))].concat();
        if templated {
            d.extend(sub(b"TPLT", &w(N1)));
        }
        for i in items {
            d.extend(i);
        }
        record(b"NPC_", id, &d)
    };
    let npcs = [
        npc(PB, 0, false, &[cnto(ONE, 10)]),
        npc(N1, 0, false, &[cnto(M1, 9)]),
        npc(NT_OWN, 0x81, true, &[cnto(M2, 1)]),
        npc(NT_INV, 0x181, true, &[cnto(M2, 1)]),
        npc(NT_ZERO, 0, true, &[cnto(M2, 1)]),
    ]
    .concat();
    let refs = [
        record(b"REFR", R_FIX, &sub(b"NAME", &w(C_FIX))),
        record(b"REFR", R_GUN, &sub(b"NAME", &w(C_GUN))),
        record(b"ACHR", A_OWN, &sub(b"NAME", &w(NT_OWN))),
        record(b"ACHR", A_INV, &sub(b"NAME", &w(NT_INV))),
        record(b"ACHR", A_ZERO, &sub(b"NAME", &w(NT_ZERO))),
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
    hedr.extend(0xA90u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    for (sig, data) in [
        (*b"GLOB", globs),
        (*b"KEYM", keym),
        (*b"MISC", misc),
        (*b"ALCH", alch),
        (*b"AMMO", ammo),
        (*b"ARMO", armo),
        (*b"WEAP", weap),
        (*b"LVLI", lists),
        (*b"CONT", cont),
        (*b"RACE", race),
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

pub(super) fn rk(id: u32) -> String {
    crate::bind::record_key(&key(id))
}

/// The store on for levels (the player at 1) and the carry weight's role.
pub(super) fn avs() -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    a.player_base = Some(key(PB));
    a.player_level = Some(1);
    a.roles.insert(Role::CarryWeight, rk(CW));
    a
}

pub(super) fn model(seed: Option<u64>, readings: Readings) -> Inventories {
    let mut i = Inventories::default();
    i.on = true;
    i.seed = seed;
    i.player_base = Some(key(PB));
    i.max = MAX;
    i.readings = readings;
    i
}

/// Gives `list` to the player once and returns the counts of `items`
/// (each `Err` with its reason when open).
pub(super) fn give(
    s: &Store,
    m: &mut Inventories,
    list: u32,
    items: &[u32],
    used: &mut Used,
) -> Vec<Result<i64, &'static str>> {
    let mut a = avs();
    m.add(s, MAX, &Holder::Player, &key(list), 1, Some(&mut a), used);
    items
        .iter()
        .map(|i| m.count(s, MAX, &Holder::Player, &rk(*i), Some(&mut a), used))
        .collect()
}

pub(super) fn all_lists() -> Readings {
    Readings {
        entry_chance: true,
        list_global: true,
        max_count: true,
        fields_no_effect: true,
        ..Readings::default()
    }
}

#[test]
fn the_switches_are_taken_from_a_command_line_and_counted() {
    let mut a: Vec<String> = [
        "--x",
        "--item-entry-chance",
        "--item-list-max-count",
        "--item-list-max-count-open",
        "cap-after",
        "--item-over-encumbered",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let r = Readings::take(&mut a).unwrap();
    assert_eq!(a, vec!["--x".to_string()]);
    assert!(r.entry_chance && r.max_count && r.over_encumbered && !r.list_global);
    assert_eq!(r.max_count_open, Some(MaxCountOpen::CapAfter));
    assert_eq!(r.words(), 5);
    assert_eq!(r.census_lines().len(), 4);
    // The open variant needs the measured reading, and a known word.
    let mut b: Vec<String> = vec!["--item-list-max-count-open".into(), "pick-first".into()];
    assert!(Readings::take(&mut b).is_err());
    let mut c: Vec<String> = vec![
        "--item-list-max-count".into(),
        "--item-list-max-count-open".into(),
        "first".into(),
    ];
    assert!(Readings::take(&mut c).is_err());
    assert!(!Readings::default().any());
}

#[test]
fn byte_10_is_an_entry_chance_of_nothing_up_to_100_and_ignored_above() {
    let s = store();
    let on = Readings {
        entry_chance: true,
        ..Readings::default()
    };
    // Off: the byte leaves the list open, as before.
    let mut used = Used::new();
    let mut m = model(Some(1), Readings::default());
    let got = give(&s, &mut m, L_E50, &[M1], &mut used);
    assert_eq!(
        got[0],
        Err("an entry's byte 10 is not zero and is not read")
    );
    // b = 100: never; b = 101: ignored, always; neither needs a source.
    for (list, want) in [(L_E100, 0), (L_E101, 1)] {
        let mut used = Used::new();
        let mut m = model(None, on);
        assert_eq!(
            give(&s, &mut m, list, &[M1], &mut used)[0],
            Ok(want),
            "{list:x}"
        );
        assert!(m.draws.is_empty());
    }
    let mut used = Used::new();
    let mut m = model(None, on);
    give(&s, &mut m, L_E100, &[M1], &mut used);
    assert!(used.contains(rules::INVENTORY_ENTRY_CHANCE));
    let mut m = model(None, on);
    let mut used = Used::new();
    give(&s, &mut m, L_E101, &[M1], &mut used);
    assert!(!used.contains(rules::INVENTORY_ENTRY_CHANCE));
    // b = 50 without a source: open; with one, about half over many draws.
    let mut m = model(None, on);
    assert!(give(&s, &mut m, L_E50, &[M1], &mut used)[0].is_err());
    let mut m = model(Some(3), on);
    let mut a = avs();
    for _ in 0..400 {
        m.add(
            &s,
            MAX,
            &Holder::Player,
            &key(L_E50),
            1,
            Some(&mut a),
            &mut used,
        );
    }
    let n = m
        .count(&s, MAX, &Holder::Player, &rk(M1), Some(&mut a), &mut used)
        .unwrap();
    assert!((140..=260).contains(&n), "{n}");
    assert_eq!(m.draws.len(), 400);
    assert!(m.draws[0].contains("entry 1 chance of nothing 50"));
    assert!(m.draws[0].contains(invstore::SOURCE_WORDS));
}

#[test]
fn a_list_global_replaces_lvld_with_its_live_value() {
    let s = store();
    let on = Readings {
        list_global: true,
        ..Readings::default()
    };
    let mut used = Used::new();
    // Off: LVLG leaves the list open.
    let mut m = model(None, Readings::default());
    assert_eq!(
        give(&s, &mut m, L_G100, &[M1], &mut used)[0],
        Err(invstore::UNREAD_FIELD)
    );
    // The stored 100 over LVLD 0: nothing; the stored 0 over LVLD 100: one.
    let mut m = model(None, on);
    assert_eq!(give(&s, &mut m, L_G100, &[M1], &mut used)[0], Ok(0));
    let mut m = model(None, on);
    assert_eq!(give(&s, &mut m, L_G0, &[M1], &mut used)[0], Ok(1));
    assert!(used.contains(rules::INVENTORY_LIST_GLOBAL));
    // The run's value (--global-values) is the live one.
    let mut m = model(None, on);
    m.live_globals.insert(rk(G100), 0.0);
    assert_eq!(give(&s, &mut m, L_G100, &[M1], &mut used)[0], Ok(1));
    let mut m = model(None, on);
    m.open_globals.insert(rk(G100));
    assert!(give(&s, &mut m, L_G100, &[M1], &mut used)[0].is_err());
}

#[test]
fn lvlm_on_a_use_all_list_of_items_gives_the_first_entries_in_record_order() {
    let s = store();
    let on = Readings {
        max_count: true,
        ..Readings::default()
    };
    let all = [M1, M2, K1, P1, A1, A2];
    let mut used = Used::new();
    let mut m = model(None, on);
    let got = give(&s, &mut m, L_MAX, &all, &mut used);
    assert_eq!(got, vec![Ok(1), Ok(1), Ok(1), Ok(0), Ok(0), Ok(0)]);
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_FIRST));
    assert!(m.draws.is_empty());
    // Off (another reading on): open.
    let mut m = model(
        None,
        Readings {
            entry_chance: true,
            ..Readings::default()
        },
    );
    assert_eq!(
        give(&s, &mut m, L_MAX, &all, &mut used)[0],
        Err(invstore::UNREAD_FIELD)
    );
    // LVLM without use-all: open, IT1 did not measure it.
    let mut m = model(Some(1), on);
    let got = give(&s, &mut m, L_MAX_PICK, &[M1], &mut used);
    assert!(got[0].unwrap_err().contains("LVLF bit 2 clear"));
}

#[test]
fn lvlm_over_entries_that_may_give_nothing_is_open_or_a_named_pending_variant() {
    let s = store();
    let mut used = Used::new();
    // Without a variant: open, naming both.
    let mut m = model(Some(1), all_lists());
    assert_eq!(
        give(&s, &mut m, L_MAXN, &[M1, M2], &mut used)[0],
        Err(invstore::LVLM_OPEN)
    );
    // Pick first: one entry picked, then given (the nested list may give
    // nothing): 0 or 1 item each time, both seen.
    let pick = Readings {
        max_count_open: Some(MaxCountOpen::PickFirst),
        ..all_lists()
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut used = Used::new();
    for seed in 0..40 {
        let mut m = model(Some(seed), pick);
        let got = give(&s, &mut m, L_MAXN, &[M1, M2], &mut used);
        let n = got[0].unwrap() + got[1].unwrap();
        assert!(n <= 1);
        seen.insert(n);
        assert!(m.draws.iter().any(|d| d.contains("max count pick")));
    }
    assert_eq!(seen.len(), 2);
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_PICK_FIRST));
    // Cap after: every entry given, one of those that gave kept: always 1.
    let cap = Readings {
        max_count_open: Some(MaxCountOpen::CapAfter),
        ..all_lists()
    };
    let mut used = Used::new();
    let mut kinds = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let mut m = model(Some(seed), cap);
        let got = give(&s, &mut m, L_MAXN, &[M1, M2], &mut used);
        assert_eq!(got[0].unwrap() + got[1].unwrap(), 1);
        kinds.insert(got[0].unwrap());
    }
    assert_eq!(kinds.len(), 2);
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_CAP_AFTER));
    for r in [
        rules::INVENTORY_EQUIP_SETTLE,
        rules::INVENTORY_UNOPENED_COUNTS,
    ] {
        assert!(rules::ALL.contains(&r), "{r}");
        assert_eq!(rules::status(r), Some("pending"), "{r}");
    }
    // AM1 refuted pick-first and cap-after (p 0 in its single-form lists):
    // kept for old runs, no longer pending.
    for r in [
        rules::INVENTORY_MAX_COUNT_PICK_FIRST,
        rules::INVENTORY_MAX_COUNT_CAP_AFTER,
    ] {
        assert!(!rules::ALL.contains(&r), "{r}");
        assert_eq!(rules::status(r), Some("refuted"), "{r}");
    }
}

#[test]
fn llkc_and_onam_change_nothing_and_lvsg_stays_open() {
    let s = store();
    let mut used = Used::new();
    let mut m = model(None, all_lists());
    assert_eq!(give(&s, &mut m, L_KW, &[M1], &mut used)[0], Ok(1));
    assert!(used.contains(rules::INVENTORY_FIELDS_NO_EFFECT));
    let mut m = model(
        None,
        Readings {
            entry_chance: true,
            ..Readings::default()
        },
    );
    assert_eq!(
        give(&s, &mut m, L_KW, &[M1], &mut used)[0],
        Err(invstore::UNREAD_FIELD)
    );
    let mut m = model(None, all_lists());
    assert_eq!(
        give(&s, &mut m, L_SG, &[M1], &mut used)[0],
        Err(invstore::LVSG_OPEN)
    );
}

#[test]
fn a_listed_weapon_leaves_the_ammo_counts_open_and_a_direct_one_does_not() {
    let s = store();
    let on = Readings {
        weapon_ammo: true,
        ..Readings::default()
    };
    let mut used = Used::new();
    let mut a = avs();
    // Off: the weapon, and no ammo.
    let mut m = model(None, Readings::default());
    assert_eq!(
        give(&s, &mut m, L_WP, &[W1, AM], &mut used),
        vec![Ok(1), Ok(0)]
    );
    // On: the ammo's count is open, and the weight with it.
    let mut m = model(None, on);
    assert_eq!(
        give(&s, &mut m, L_WP, &[W1, AM], &mut used),
        vec![Ok(1), Err(invstore::AMMO_OPEN)]
    );
    assert!(used.contains(rules::INVENTORY_LISTED_WEAPON_AMMO));
    assert_eq!(
        m.carried_weight(&s, MAX, &Holder::Player, Some(&mut a), &mut used),
        Err(invstore::AMMO_OPEN)
    );
    assert_eq!(
        m.remove(
            &s,
            MAX,
            &Holder::Player,
            &rk(AM),
            1,
            Some(&mut a),
            &mut used
        ),
        Err(invstore::AMMO_OPEN)
    );
    // The caller's count of an ammo item stands.
    m.set_count(
        &s,
        MAX,
        &Holder::Player,
        &rk(AM),
        5,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(
        m.count(&s, MAX, &Holder::Player, &rk(AM), Some(&mut a), &mut used),
        Ok(5)
    );
    // A weapon given directly (IT1's AddItem of a weapon) brings none.
    let mut m = model(None, on);
    m.add(
        &s,
        MAX,
        &Holder::Player,
        &key(W1),
        1,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(
        m.count(&s, MAX, &Holder::Player, &rk(AM), Some(&mut a), &mut used),
        Ok(0)
    );
}

#[test]
fn a_templated_base_without_the_inventory_bit_holds_its_own_entries() {
    let s = store();
    let mut used = Used::new();
    let mut a = avs();
    let on = Readings {
        template_own: true,
        ..Readings::default()
    };
    let count = |m: &mut Inventories, who: u32, a: &mut ActorValues, used: &mut Used| {
        m.count(&s, MAX, &Holder::Ref(key(who)), &rk(M2), Some(a), used)
    };
    let mut off = model(None, Readings::default());
    assert_eq!(
        count(&mut off, A_OWN, &mut a, &mut used),
        Err(invstore::TEMPLATED)
    );
    let mut m = model(None, on);
    assert_eq!(count(&mut m, A_OWN, &mut a, &mut used), Ok(1));
    assert!(used.contains(rules::INVENTORY_TEMPLATE_OWN));
    assert_eq!(
        count(&mut m, A_INV, &mut a, &mut used),
        Err(invstore::TEMPLATED_INVENTORY)
    );
    assert_eq!(
        count(&mut m, A_ZERO, &mut a, &mut used),
        Err(invstore::TEMPLATED_NO_FLAGS)
    );
}

#[test]
fn a_never_opened_containers_weight_and_value_are_its_records_sums() {
    let s = store();
    let mut used = Used::new();
    let mut a = avs();
    let mut m = model(None, Readings::default());
    let c = Holder::Ref(key(R_FIX));
    // 3 of M1 (0.5, 5) and 1 of A1 (3.0, 10).
    assert_eq!(
        m.carried_weight(&s, MAX, &c, Some(&mut a), &mut used),
        Ok(4.5)
    );
    assert_eq!(m.held_value(&s, MAX, &c, Some(&mut a), &mut used), Ok(25));
    assert_eq!(
        rules::status(rules::INVENTORY_UNOPENED_SUMS),
        Some("observed")
    );
}

#[test]
fn over_encumbered_is_weight_above_carry_weight_never_equal() {
    assert!(!invstore::over_encumbered(210.0, 210.0));
    assert!(invstore::over_encumbered(211.0, 210.0));
    assert!(!invstore::over_encumbered(209.0, 210.0));
    let s = store();
    let mut used = Used::new();
    let mut a = avs();
    a.set_base(&Holder::Player, &rk(CW), 10.0);
    let on = Readings {
        over_encumbered: true,
        ..Readings::default()
    };
    // The player holds 10 of an item of weight 1: equal, not over.
    let mut m = model(None, on);
    assert_eq!(m.player_over(&s, MAX, &mut a, &mut used), Ok(false));
    m.add(
        &s,
        MAX,
        &Holder::Player,
        &key(ONE),
        1,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(m.player_over(&s, MAX, &mut a, &mut used), Ok(true));
    assert!(used.contains(rules::INVENTORY_OVER_ENCUMBERED));
    // Through the run state, as a stepped run reads it for its driver.
    let mut st = RunState {
        avs: a.clone(),
        items: model(None, on),
        ..Default::default()
    };
    assert!(!invstore_run::refresh_burden(&mut st, &s, MAX).is_empty());
    assert_eq!(st.items.burden, Some(Ok(false)));
    st.items.add(
        &s,
        MAX,
        &Holder::Player,
        &key(ONE),
        1,
        Some(&mut st.avs),
        &mut used,
    );
    invstore_run::refresh_burden(&mut st, &s, MAX);
    assert_eq!(st.items.burden, Some(Ok(true)));
    // Off: nothing read.
    let mut off = RunState {
        avs: a.clone(),
        items: model(None, Readings::default()),
        ..Default::default()
    };
    assert!(invstore_run::refresh_burden(&mut off, &s, MAX).is_empty());
    assert_eq!(off.items.burden, None);
    // Without the store the state is open with its reason.
    let mut no = RunState {
        items: model(None, on),
        ..Default::default()
    };
    invstore_run::refresh_burden(&mut no, &s, MAX);
    assert!(matches!(no.items.burden, Some(Err(_))));
    // The weight line names the state with the switch on.
    let mut m = model(None, on);
    let line = invstore::player_weight_line(&mut m, &mut a, &s, MAX);
    assert!(line.contains("not over-encumbered"), "{line}");
}

#[test]
fn equip_settles_within_a_second_with_its_pending_switch() {
    let s = store();
    let mut used = Used::new();
    let mut a = avs();
    let p = Holder::Player;
    let worn = |m: &mut Inventories, i: u32, a: &mut ActorValues, used: &mut Used| {
        m.is_worn(&s, MAX, &p, &rk(i), Some(a), used)
    };
    // Off: at once.
    let mut m = model(None, Readings::default());
    m.equip(&s, MAX, &p, &key(A1), Some(&mut a), &mut used);
    assert_eq!(worn(&mut m, A1, &mut a, &mut used), Ok(true));
    // On: open before 1 s, settled at 1 s; what it took off too.
    let mut m = model(
        None,
        Readings {
            equip_settle: true,
            ..Readings::default()
        },
    );
    m.now = 10.0;
    m.equip(&s, MAX, &p, &key(A1), Some(&mut a), &mut used);
    m.now = 10.5;
    assert_eq!(worn(&mut m, A1, &mut a, &mut used), Err(invstore::SETTLING));
    m.now = 11.0;
    assert_eq!(worn(&mut m, A1, &mut a, &mut used), Ok(true));
    m.equip(&s, MAX, &p, &key(A2), Some(&mut a), &mut used);
    m.now = 11.9;
    assert_eq!(worn(&mut m, A1, &mut a, &mut used), Err(invstore::SETTLING));
    assert_eq!(worn(&mut m, A2, &mut a, &mut used), Err(invstore::SETTLING));
    m.now = 12.0;
    // Taken off and still held: the item step's answer (not settled by
    // this rule).
    assert_eq!(
        worn(&mut m, A1, &mut a, &mut used),
        Err("whether an actor wears an item it holds beyond its outfit is not established")
    );
    assert_eq!(worn(&mut m, A2, &mut a, &mut used), Ok(true));
    assert!(used.contains(rules::INVENTORY_EQUIP_SETTLE));
}

#[test]
fn the_it1_rules_are_supported_and_cite_the_result_file() {
    for r in rules::MEASURED_IT1 {
        assert!(rules::MEASURED.contains(&r), "{r}");
        assert!(!rules::ALL.contains(&r), "{r}");
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r} has no row"));
        let cols: Vec<&str> = row.split('\t').collect();
        assert!(matches!(cols[5], "supported" | "observed"), "{r}");
        assert!(cols[6].contains("it1-windows-2026-12-05.json"), "{r}");
    }
}
