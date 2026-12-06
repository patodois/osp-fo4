//! The conditions state step (`crate::condstate`, `spec/conditions.md`,
//! The state step): the record readers, the state functions behind their
//! switches (off by default), the run's state first under `RunFacts`, and
//! the natives this step answers, over a synthetic plugin (no game data).
use super::quest::{group, key, record, sub, Owned};
use crate::{
    cond::{eval_one, Facts, Party, StaticFacts, Switches, Truth, NOT_EVALUATED, STATE},
    condstate::{self, Grid},
    quest::{QuestHost, RunFacts},
    rules, runstate, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{actor::Context, condition::Ctda, typed::Store};

pub(super) const F1: u32 = 0x800;
pub(super) const F2: u32 = 0x801;
pub(super) const F3: u32 = 0x802;
pub(super) const PK: u32 = 0x810;
pub(super) const PK2: u32 = 0x811;
pub(super) const KW: u32 = 0x820;
pub(super) const KW_RACE: u32 = 0x821;
pub(super) const KW_NONE: u32 = 0x822;
pub(super) const RACE: u32 = 0x830;
/// ACBS bit 0 set; in F1 at rank 2 and in F2 at rank -1; perk PK; keyword KW.
pub(super) const N1: u32 = 0x840;
/// ACBS bit 0 clear; no lists.
pub(super) const N2: u32 = 0x841;
/// Templated on N1.
pub(super) const NT: u32 = 0x842;
/// The player's base: in F1 at rank 0, perk PK2.
pub(super) const PB: u32 = 0x843;
pub(super) const L_TOP: u32 = 0x850;
pub(super) const L_BELOW: u32 = 0x851;
pub(super) const L_OTHER: u32 = 0x852;
/// L_TOP's parent, and its parent in turn.
pub(super) const L_ROOT: u32 = 0x853;
pub(super) const L_GREAT: u32 = 0x854;
/// An interior cell at L_BELOW.
pub(super) const C1: u32 = 0x860;
pub(super) const A1: u32 = 0x861;
pub(super) const A2: u32 = 0x862;
pub(super) const AT: u32 = 0x863;
/// An interior cell naming no location.
pub(super) const C2: u32 = 0x870;
pub(super) const A3: u32 = 0x871;
pub(super) const WRLD: u32 = 0x880;
/// The exterior cell at grid square (0, 0), at L_OTHER.
pub(super) const CX: u32 = 0x881;
pub(super) const AX: u32 = 0x882;
pub(super) const GLOB: u32 = 0x890;

pub(super) fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn snam(f: u32, rank: i8) -> Vec<u8> {
    let mut d = w(f);
    d.push(rank as u8);
    sub(b"SNAM", &d)
}
fn prkr(p: u32) -> Vec<u8> {
    let mut d = w(p);
    d.push(1);
    sub(b"PRKR", &d)
}
fn kwda(ks: &[u32]) -> Vec<u8> {
    [
        sub(b"KSIZ", &w(ks.len() as u32)),
        sub(b"KWDA", &ks.iter().flat_map(|k| w(*k)).collect::<Vec<u8>>()),
    ]
    .concat()
}
fn acbs(flags: u32) -> Vec<u8> {
    let mut d = flags.to_le_bytes().to_vec();
    d.extend([0u8; 16]);
    sub(b"ACBS", &d)
}
fn data(p: [f32; 3]) -> Vec<u8> {
    let mut d = Vec::new();
    for v in p.into_iter().chain([0.0; 3]) {
        d.extend(v.to_le_bytes());
    }
    d
}
fn achr(id: u32, base: u32, p: [f32; 3]) -> Vec<u8> {
    record(
        b"ACHR",
        id,
        &[sub(b"NAME", &w(base)), sub(b"DATA", &data(p))].concat(),
    )
}
fn npc(id: u32, rest: &[Vec<u8>]) -> Vec<u8> {
    let mut d = sub(b"EDID", b"N\0");
    for r in rest {
        d.extend(r);
    }
    record(b"NPC_", id, &d)
}

pub(super) fn store() -> Store {
    let facts = [F1, F2, F3]
        .map(|f| record(b"FACT", f, &sub(b"EDID", b"F\0")))
        .concat();
    let perks = [PK, PK2]
        .map(|p| record(b"PERK", p, &sub(b"EDID", b"P\0")))
        .concat();
    let kws = [KW, KW_RACE, KW_NONE]
        .map(|k| record(b"KYWD", k, &sub(b"EDID", b"K\0")))
        .concat();
    let race = record(
        b"RACE",
        RACE,
        &[sub(b"EDID", b"R\0"), kwda(&[KW_RACE])].concat(),
    );
    let npcs = [
        npc(
            N1,
            &[
                acbs(1),
                sub(b"RNAM", &w(RACE)),
                snam(F1, 2),
                snam(F2, -1),
                prkr(PK),
                kwda(&[KW]),
            ],
        ),
        npc(N2, &[acbs(0), sub(b"RNAM", &w(RACE))]),
        npc(NT, &[acbs(0), sub(b"TPLT", &w(N1)), sub(b"RNAM", &w(RACE))]),
        npc(
            PB,
            &[acbs(0), sub(b"RNAM", &w(RACE)), snam(F1, 0), prkr(PK2)],
        ),
    ]
    .concat();
    let locs = [
        record(
            b"LCTN",
            L_TOP,
            &[sub(b"EDID", b"L\0"), sub(b"PNAM", &w(L_ROOT))].concat(),
        ),
        record(
            b"LCTN",
            L_ROOT,
            &[sub(b"EDID", b"L\0"), sub(b"PNAM", &w(L_GREAT))].concat(),
        ),
        record(b"LCTN", L_GREAT, &sub(b"EDID", b"L\0")),
        record(
            b"LCTN",
            L_BELOW,
            &[sub(b"EDID", b"L\0"), sub(b"PNAM", &w(L_TOP))].concat(),
        ),
        record(b"LCTN", L_OTHER, &sub(b"EDID", b"L\0")),
    ]
    .concat();
    let glob = record(
        b"GLOB",
        GLOB,
        &[
            sub(b"EDID", b"G\0"),
            sub(b"FNAM", b"f"),
            sub(b"FLTV", &3f32.to_le_bytes()),
        ]
        .concat(),
    );
    let interior = |id: u32, loc: Option<u32>, refs: Vec<u8>| {
        let mut d = [sub(b"EDID", b"C\0"), sub(b"DATA", &1u16.to_le_bytes())].concat();
        if let Some(l) = loc {
            d.extend(sub(b"XLCN", &w(l)));
        }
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
                C1,
                Some(L_BELOW),
                [
                    achr(A1, N1, [0.0; 3]),
                    achr(A2, N2, [0.0; 3]),
                    achr(AT, NT, [0.0; 3]),
                ]
                .concat(),
            ),
            interior(C2, None, achr(A3, N2, [0.0; 3])),
        ]
        .concat(),
    );
    let mut xclc = 0i32.to_le_bytes().to_vec();
    xclc.extend(0i32.to_le_bytes());
    xclc.extend(0u32.to_le_bytes());
    let cx = record(
        b"CELL",
        CX,
        &[
            sub(b"EDID", b"X\0"),
            sub(b"DATA", &2u16.to_le_bytes()),
            sub(b"XCLC", &xclc),
            sub(b"XLCN", &w(L_OTHER)),
        ]
        .concat(),
    );
    let world = [
        record(b"WRLD", WRLD, &sub(b"EDID", b"W\0")),
        group(
            1,
            WRLD.to_le_bytes(),
            &[
                cx,
                group(
                    6,
                    CX.to_le_bytes(),
                    &group(9, CX.to_le_bytes(), &achr(AX, N2, [1000.0, 1000.0, 0.0])),
                ),
            ]
            .concat(),
        ),
    ]
    .concat();
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(30u32.to_le_bytes());
    hedr.extend(0x990u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    plugin.extend(group(0, *b"KYWD", &kws));
    plugin.extend(group(0, *b"GLOB", &glob));
    plugin.extend(group(0, *b"FACT", &facts));
    plugin.extend(group(0, *b"RACE", &race));
    plugin.extend(group(0, *b"NPC_", &npcs));
    plugin.extend(group(0, *b"PERK", &perks));
    plugin.extend(group(0, *b"CELL", &cells));
    plugin.extend(group(0, *b"WRLD", &world));
    plugin.extend(group(0, *b"LCTN", &locs));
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

pub(super) const MAX: u64 = 1 << 24;

pub(super) fn rk(id: u32) -> String {
    crate::bind::record_key(&key(id))
}

/// A CTDA comparing `== value` (byte0 0), run on the reference word
/// (`run_on` 2) or another run-on word.
pub(super) fn ctda(function: u16, value: f32, p1: u32, run_on: u32, reference: u32) -> Ctda {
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

pub(super) fn cx(s: &Store) -> Context<'_> {
    Context {
        order: s.order(),
        plugin: 0,
    }
}

pub(super) fn why(t: &Truth) -> &'static str {
    match t {
        Truth::Undetermined(w) => w[0].why,
        _ => "decided",
    }
}

pub(super) fn state_all() -> Switches {
    let mut s = Switches::all();
    for (f, _) in STATE {
        assert!(s.state_on(f));
    }
    s
}

/// W2g: the data host's kept faction ranks and keywords answer as the
/// readers do, the second time from what it kept.
#[test]
fn the_kept_ranks_and_keywords_answer_as_the_readers() {
    let s = store();
    let d = crate::data::DataHost::new(&s, MAX);
    for _ in 0..2 {
        for base in [N1, N2, NT] {
            for f in [F1, F2, F3] {
                assert_eq!(
                    d.faction_rank_stored(&key(base), &rk(f)),
                    condstate::faction_ranks(&s, MAX, &key(base)).map(|m| m.get(&rk(f)).copied())
                );
            }
            for kw in [KW, KW_RACE, KW_NONE] {
                assert_eq!(
                    d.base_has_keyword_stored(&key(base), &key(kw)),
                    condstate::base_has_keyword(&s, MAX, &key(base), &key(kw))
                );
            }
        }
    }
}

#[test]
fn the_readers_take_snam_ranks_prkr_acbs_bit_0_and_leave_a_template_open() {
    let s = store();
    let ranks = condstate::faction_ranks(&s, MAX, &key(N1)).unwrap();
    assert_eq!(ranks.get(&rk(F1)), Some(&2));
    assert_eq!(ranks.get(&rk(F2)), Some(&-1));
    assert_eq!(ranks.get(&rk(F3)), None);
    assert!(condstate::faction_ranks(&s, MAX, &key(N2))
        .unwrap()
        .is_empty());
    assert!(condstate::perks(&s, MAX, &key(N1))
        .unwrap()
        .contains(&rk(PK)));
    assert_eq!(condstate::sex(&s, MAX, &key(N1)), Ok(1));
    assert_eq!(condstate::sex(&s, MAX, &key(N2)), Ok(0));
    for r in [
        condstate::sex(&s, MAX, &key(NT)).map(|_| ()),
        condstate::perks(&s, MAX, &key(NT)).map(|_| ()),
        condstate::faction_ranks(&s, MAX, &key(NT)).map(|_| ()),
    ] {
        assert_eq!(
            r,
            Err("a templated actor base: which template gives the trait is not established")
        );
    }
    // Not an actor base.
    assert!(condstate::sex(&s, MAX, &key(RACE)).is_err());
    // Keywords: the base's and its race's; a template leaves an absent one open.
    assert_eq!(
        condstate::base_has_keyword(&s, MAX, &key(N1), &key(KW)),
        Ok(true)
    );
    assert_eq!(
        condstate::base_has_keyword(&s, MAX, &key(N2), &key(KW_RACE)),
        Ok(true)
    );
    assert_eq!(
        condstate::base_has_keyword(&s, MAX, &key(N2), &key(KW_NONE)),
        Ok(false)
    );
    assert!(condstate::base_has_keyword(&s, MAX, &key(NT), &key(KW_NONE)).is_err());
    // Where a placed actor stands as stored, and the cell's location.
    let mut g = Grid::default();
    assert_eq!(
        condstate::stored_cell(&s, MAX, &key(A1), &mut g),
        Ok(key(C1))
    );
    assert_eq!(
        condstate::stored_cell(&s, MAX, &key(AX), &mut g),
        Ok(key(CX))
    );
    assert_eq!(
        condstate::cell_location(&s, MAX, &key(C1)),
        Ok(key(L_BELOW))
    );
    assert_eq!(
        condstate::cell_location(&s, MAX, &key(CX)),
        Ok(key(L_OTHER))
    );
    assert!(condstate::cell_location(&s, MAX, &key(C2)).is_err());
    // The location named, another, and one below it (open).
    assert_eq!(
        condstate::location_is(&s, MAX, &key(L_BELOW), &key(L_BELOW)),
        Ok(true)
    );
    assert_eq!(
        condstate::location_is(&s, MAX, &key(L_BELOW), &key(L_OTHER)),
        Ok(false)
    );
    assert!(condstate::location_is(&s, MAX, &key(L_BELOW), &key(L_TOP)).is_err());
    // The player's base only where named.
    assert_eq!(
        condstate::base_of_party(&s, MAX, &Party::Player, None),
        Err(condstate::NO_PLAYER_BASE)
    );
    assert_eq!(
        condstate::base_of_party(&s, MAX, &Party::Record(key(A1)), None),
        Ok(key(N1))
    );
}

#[test]
fn the_state_functions_are_off_by_default_and_each_names_its_pending_rule() {
    let s = store();
    let c = cx(&s);
    // Off: not evaluated, as before.
    let mut f = StaticFacts::new_game(&s, MAX);
    for (fun, _) in STATE {
        if fun == 74 {
            continue;
        }
        let (t, _) = eval_one(&ctda(fun, 1.0, F1, 2, A1), c, "t", &mut f);
        assert_eq!(why(&t), NOT_EVALUATED, "{fun}");
    }
    // Only the state step's indexes take a switch.
    assert!(!Switches::all().state_on(14));
    let mut f = StaticFacts::new_game(&s, MAX)
        .with_switches(state_all())
        .with_player_word()
        .with_player_base(key(PB));
    let mut is = |fun: u16, v: f32, p1: u32, reference: u32| {
        let (t, used) = eval_one(&ctda(fun, v, p1, 2, reference), c, "t", &mut f);
        (t, used)
    };
    // 71: member of F1 (rank 2) and of F2 (rank -1 is listed but not a member).
    let (t, used) = is(71, 1.0, F1, A1);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_71_FACTION_BASE));
    assert_eq!(is(71, 0.0, F2, A1).0, Truth::True);
    assert_eq!(is(71, 0.0, F3, A1).0, Truth::True);
    // 73: the rank as stored; no membership is open.
    let (t, used) = is(73, 2.0, F1, A1);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_73_FACTION_RANK));
    assert_eq!(is(73, -1.0, F2, A1).0, Truth::True);
    assert_eq!(
        why(&is(73, 0.0, F3, A1).0),
        "not in the faction: the value for no membership is not established"
    );
    // The player's base where named (the reference word 0x14).
    assert_eq!(is(71, 1.0, F1, 0x14).0, Truth::True);
    assert_eq!(is(448, 1.0, PK2, 0x14).0, Truth::True);
    // 70: ACBS bit 0 against parameter 1; the player's is the caller's.
    let (t, used) = is(70, 1.0, 1, A1);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_70_BASE_SEX));
    assert_eq!(is(70, 1.0, 0, A2).0, Truth::True);
    assert_eq!(
        why(&is(70, 1.0, 0, 0x14).0),
        "the player's sex is the caller's (--cond-70-player-sex)"
    );
    // 448 and 560 from the base's lists (560 with the race's keywords).
    assert_eq!(is(448, 1.0, PK, A1).0, Truth::True);
    assert_eq!(is(448, 0.0, PK, A2).0, Truth::True);
    assert_eq!(is(560, 1.0, KW, A1).0, Truth::True);
    assert_eq!(is(560, 1.0, KW_RACE, A2).0, Truth::True);
    assert_eq!(is(560, 0.0, KW_NONE, A2).0, Truth::True);
    // A templated base stays open.
    assert!(matches!(is(71, 1.0, F1, AT).0, Truth::Undetermined(_)));
    assert!(matches!(
        is(560, 0.0, KW_NONE, AT).0,
        Truth::Undetermined(_)
    ));
    // 67 and 359 where the record places the actor.
    let (t, used) = is(67, 1.0, C1, A1);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_67_CELL));
    assert!(used.contains(rules::WORLD_PLACED_POSITION));
    assert_eq!(is(67, 1.0, CX, AX).0, Truth::True);
    assert_eq!(is(67, 0.0, C1, A3).0, Truth::True);
    assert_eq!(is(359, 1.0, L_BELOW, A1).0, Truth::True);
    assert_eq!(is(359, 1.0, L_OTHER, AX).0, Truth::True);
    assert_eq!(is(359, 0.0, L_OTHER, A1).0, Truth::True);
    assert!(matches!(is(359, 1.0, L_TOP, A1).0, Truth::Undetermined(_)));
    assert_eq!(
        why(&is(359, 0.0, L_OTHER, A3).0),
        "the cell names no location"
    );
    assert_eq!(
        why(&is(67, 1.0, C1, 0x14).0),
        "where the player stands is not in the new-game state"
    );
    // 46: the new game has raised no death; 45 is a named placeholder.
    assert_eq!(
        why(&is(46, 0.0, 0, A1).0),
        "the run raised no death of the actor: whether it lives is not in the state"
    );
    assert_eq!(why(&is(45, 0.0, 0, A1).0), crate::cond::DETECTION);
    // A parameter of the wrong record type is refused.
    assert!(matches!(is(71, 1.0, PK, A1).0, Truth::Undetermined(_)));
    // 74 under its switch reads the stored value where no run keeps one.
    let (t, used) = is(74, 3.0, GLOB, 0);
    assert_eq!(t, Truth::True);
    assert!(!used.contains(rules::COND_FN_74_RUN_VALUE));
    // Every rule the step names is registered, pending or measured.
    // (C1 moved those it confirmed to the measured list.)
    for (_, r) in STATE {
        assert!(
            rules::ALL.contains(&r) || rules::MEASURED.contains(&r),
            "{r}"
        );
    }
    for r in [
        rules::FACTION_RANK_NATIVE,
        rules::BASE_SEX_NATIVE,
        rules::PERK_ACTOR_BASE_LIST,
    ] {
        assert!(
            rules::ALL.contains(&r) || rules::MEASURED.contains(&r),
            "{r}"
        );
    }
}

#[test]
fn a_run_answers_from_its_changes_first_and_only_with_its_readings_on() {
    let s = store();
    let b = Budget::new(MAX);
    let host = QuestHost::new(&s, MAX);
    let mut world = crate::World::default();
    let a1 = Party::Record(key(A1));
    {
        let mut rf = RunFacts::of(&host, &mut world, None, None);
        // The readings off: open with the switch named.
        assert!(rf
            .faction_rank(&a1, &rk(F1))
            .unwrap_err()
            .contains("--factions-base"));
        assert!(rf
            .has_perk(&a1, &rk(PK))
            .unwrap_err()
            .contains("--perks-base"));
        assert!(rf
            .has_keyword(&a1, &key(KW))
            .unwrap_err()
            .contains("--keywords"));
        assert!(rf.state_dead(&a1).unwrap_err().contains("--dead-state"));
        assert!(rf
            .state_base(&Party::Player)
            .unwrap_err()
            .contains("--player-base-object"));
    }
    world.runstate.factions = true;
    world.runstate.perks = true;
    world.keywords.records = true;
    world.fights.dead_state = true;
    world.player_base_object = Some(key(PB));
    let a1k = rk(A1);
    world
        .runstate
        .faction_changes
        .insert((a1k.clone(), rk(F3)), true);
    world
        .runstate
        .faction_ranks
        .insert((a1k.clone(), rk(F3)), 4);
    world
        .runstate
        .faction_changes
        .insert((a1k.clone(), rk(F1)), false);
    world.runstate.player_perks.insert(rk(PK), true);
    let o = crate::data::record_object(&mut world, &s, &key(A1), "actor", &b).unwrap();
    world.fights.dead.insert(o);
    let mut rf = RunFacts::of(&host, &mut world, None, None);
    // The run's changes first, then the base's list.
    assert_eq!(rf.faction_rank(&a1, &rk(F3)), Ok(Some(4)));
    assert_eq!(rf.faction_rank(&a1, &rk(F1)), Ok(None));
    assert_eq!(rf.faction_rank(&a1, &rk(F2)), Ok(Some(-1)));
    assert_eq!(rf.faction_rank(&Party::Player, &rk(F1)), Ok(Some(0)));
    assert_eq!(rf.has_perk(&Party::Player, &rk(PK)), Ok(true));
    assert_eq!(rf.has_perk(&Party::Player, &rk(PK2)), Ok(true));
    assert_eq!(rf.has_perk(&a1, &rk(PK)), Ok(true));
    assert_eq!(rf.has_keyword(&a1, &key(KW)), Ok(true));
    assert_eq!(rf.state_dead(&a1), Ok(true));
    assert!(rf.state_dead(&Party::Record(key(A2))).is_err());
}

#[test]
fn function_74_under_its_switch_reads_the_value_the_run_set() {
    let s = store();
    let host = QuestHost::new(&s, MAX);
    let mut world = crate::World::default();
    world.runstate.globals = true;
    world.runstate.values.insert(rk(GLOB), 7.0);
    let c = ctda(74, 7.0, GLOB, 0, 0);
    let mut rf = RunFacts::of(&host, &mut world, None, None);
    // Off: the stored value (3), as before.
    let (t, _) = eval_one(&c, cx(&s), "t", &mut rf);
    assert_eq!(t, Truth::False);
    drop(rf);
    let mut sw = Switches::all();
    sw.state_on(74);
    let mut h2 = QuestHost::new(&s, MAX);
    h2.cond.switches = sw;
    let mut rf = RunFacts::of(&h2, &mut world, None, None);
    let (t, used) = eval_one(&c, cx(&s), "t", &mut rf);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_74_RUN_VALUE));
}

pub(super) fn call(script: &str, name: &str, receiver: usize, args: Vec<Val>) -> NativeCall {
    NativeCall {
        script: script.into(),
        name: name.into(),
        receiver: Some(Val::Object(receiver)),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: "none".into(),
    }
}

#[test]
fn the_natives_answer_rank_sex_and_an_actors_perks_only_with_their_switches() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let obj = |w: &mut crate::World, id: u32, ty: &str| {
        crate::data::record_object(w, &s, &key(id), ty, &b).unwrap()
    };
    let a1 = obj(w, A1, "actor");
    let at = obj(w, AT, "actor");
    let f1 = Val::Object(obj(w, F1, "faction"));
    let f3 = Val::Object(obj(w, F3, "faction"));
    let pk = Val::Object(obj(w, PK, "perk"));
    let n1 = obj(w, N1, "actorbase");
    let nt = obj(w, NT, "actorbase");
    let int = |r: Option<Reply>| match r {
        Some(Reply::Value(Val::Int(n))) => Some(n),
        Some(Reply::Value(Val::Bool(v))) => Some(i32::from(v)),
        _ => None,
    };
    let rank = |o: usize, f: &Val| call("actor", "getfactionrank", o, vec![f.clone()]);
    let sex = |o: usize| call("actorbase", "getsex", o, Vec::new());
    let has = |o: usize| call("actor", "hasperk", o, vec![pk.clone()]);
    // Off: left to the other hosts.
    assert!(runstate::native(&s, MAX, &rank(a1, &f1), w).is_none());
    assert!(runstate::native(&s, MAX, &sex(n1), w).is_none());
    w.runstate.factions = true;
    assert!(runstate::native(&s, MAX, &rank(a1, &f1), w).is_none());
    w.runstate.faction_rank_native = true;
    w.runstate.base_sex = true;
    assert_eq!(int(runstate::native(&s, MAX, &rank(a1, &f1), w)), Some(2));
    assert!(w.runstate.used.contains(&rules::FACTION_RANK_NATIVE));
    // Not a member: the value is not established.
    assert!(runstate::native(&s, MAX, &rank(a1, &f3), w).is_none());
    // A rank the run set comes first.
    let set = call("actor", "setfactionrank", a1, vec![f3.clone(), Val::Int(3)]);
    assert!(runstate::native(&s, MAX, &set, w).is_some());
    assert_eq!(int(runstate::native(&s, MAX, &rank(a1, &f3), w)), Some(3));
    let rm = call("actor", "removefromfaction", a1, vec![f1.clone()]);
    assert!(runstate::native(&s, MAX, &rm, w).is_some());
    assert!(runstate::native(&s, MAX, &rank(a1, &f1), w).is_none());
    // A templated base stays open.
    assert!(runstate::native(&s, MAX, &rank(at, &f1), w).is_none());
    assert_eq!(int(runstate::native(&s, MAX, &sex(n1), w)), Some(1));
    assert!(runstate::native(&s, MAX, &sex(nt), w).is_none());
    assert!(w.runstate.used.contains(&rules::BASE_SEX_NATIVE));
    // HasPerk on an actor: only with --perks-actors, and not after the run
    // changed its perks.
    w.runstate.perks = true;
    assert!(runstate::native(&s, MAX, &has(a1), w).is_none());
    w.runstate.perks_actors = true;
    assert_eq!(int(runstate::native(&s, MAX, &has(a1), w)), Some(1));
    assert!(w.runstate.used.contains(&rules::PERK_ACTOR_BASE_LIST));
    let add = call("actor", "addperk", a1, vec![pk.clone()]);
    assert!(runstate::native(&s, MAX, &add, w).is_none());
    assert!(runstate::native(&s, MAX, &has(a1), w).is_none());
}
