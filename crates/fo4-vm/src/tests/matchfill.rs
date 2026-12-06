//! Aliases filled by a search over placed references (`crate::matchfill`,
//! `spec/vm.md`, Alias fills by search), over a synthetic plugin (no game
//! data): the index, the narrowing, the candidate as the subject, the
//! functions read only on a candidate (561, 562, 560 past a template), and
//! the quest host's answers with the switches off and on.
use super::quest::{group, key, record, sub, Owned};
use crate::{
    cond::{StaticFacts, Switches},
    matchfill::{self, MatchIndex},
    quest::{self, QuestHost},
    rules, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{actor::Context, condition::Condition, typed::Store};
use std::rc::Rc;

const Q: u32 = 0x900;
const KW: u32 = 0x910;
const KLOC: u32 = 0x911;
const KX: u32 = 0x912;
const KD: u32 = 0x913;
const L_SET: u32 = 0x920;
const L_CHILD: u32 = 0x921;
const RT: u32 = 0x930;
/// Bases: B1 with KW, B2 none, B3 with KD, B4 with KX.
const B1: u32 = 0x940;
const B2: u32 = 0x941;
const B3: u32 = 0x942;
const B4: u32 = 0x943;
const RACE: u32 = 0x950;
const N0: u32 = 0x951;
/// Templated on the leveled list LV, whose one entry is N0.
const NT: u32 = 0x952;
const LV: u32 = 0x953;
/// An interior cell at L_SET: P1, P2 (B1), P3 (B2, XLRT RT), PD (B3,
/// initially disabled), A1 (NT). L_SET's special references name P2 with
/// RT.
const C_SET: u32 = 0x960;
const P1: u32 = 0x961;
const P2: u32 = 0x962;
const P3: u32 = 0x963;
const PD: u32 = 0x964;
const A1: u32 = 0x965;
/// An interior cell at L_CHILD (below L_SET): P4 (B4).
const C_CHILD: u32 = 0x970;
const P4: u32 = 0x971;
/// An interior cell naming no location: P5 (B1).
const C_NONE: u32 = 0x980;
const P5: u32 = 0x981;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn kwda(ks: &[u32]) -> Vec<u8> {
    [
        sub(b"KSIZ", &w(ks.len() as u32)),
        sub(b"KWDA", &ks.iter().flat_map(|k| w(*k)).collect::<Vec<u8>>()),
    ]
    .concat()
}
fn ctda(function: u16, p1: u32, or: bool) -> Vec<u8> {
    let mut d = vec![0u8; 32];
    d[0] = u8::from(or);
    d[4..8].copy_from_slice(&1.0f32.to_le_bytes());
    d[8..10].copy_from_slice(&function.to_le_bytes());
    d[12..16].copy_from_slice(&w(p1));
    d[28..32].copy_from_slice(&(-1i32).to_le_bytes());
    d
}
fn placed(sig: &[u8; 4], id: u32, base: u32, rest: &[Vec<u8>]) -> Vec<u8> {
    let mut d = [sub(b"NAME", &w(base)), sub(b"DATA", &[0u8; 24])].concat();
    for r in rest {
        d.extend(r);
    }
    record(sig, id, &d)
}
fn alias(collection: bool, id: u32, conds: &[Vec<u8>]) -> Vec<u8> {
    let mut v = Vec::new();
    if collection {
        v.extend(sub(b"ALCS", &w(id)));
        v.extend(sub(b"ALMI", &[0]));
    }
    v.extend(
        [
            sub(b"ALST", &w(id)),
            sub(b"ALID", b"A\0"),
            sub(b"FNAM", &w(0)),
        ]
        .concat(),
    );
    for c in conds {
        v.extend(sub(b"CTDA", c));
    }
    v.extend(sub(b"ALED", &[]));
    v
}

/// Q starts with the game. Aliases: 0 by base B2; 1 by ref type RT (P2
/// through L_SET's rows, P3 through its XLRT); 2 a collection by KW and
/// L_SET's location keyword; 3 by base B3 (only PD, initially disabled); 4
/// by a function that does not narrow; 5 by KX and the location keyword (P4,
/// whose location's parent holds it); 6 by base B2 or base B1 (an OR group).
fn store() -> Store {
    let mut dnam = 0x0001u16.to_le_bytes().to_vec();
    dnam.extend([30, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let qd = [
        sub(b"EDID", b"Q\0"),
        sub(b"DNAM", &dnam),
        sub(b"ANAM", &w(7)),
        alias(false, 0, &[ctda(72, B2, false)]),
        alias(false, 1, &[ctda(561, RT, false)]),
        alias(true, 2, &[ctda(562, KLOC, false), ctda(560, KW, false)]),
        alias(false, 3, &[ctda(72, B3, false)]),
        alias(false, 4, &[ctda(14, B1, false)]),
        alias(false, 5, &[ctda(560, KX, false), ctda(562, KLOC, false)]),
        alias(false, 6, &[ctda(72, B2, true), ctda(72, B1, false)]),
    ]
    .concat();
    let kws = [KW, KLOC, KX, KD]
        .map(|k| record(b"KYWD", k, &sub(b"EDID", b"K\0")))
        .concat();
    let mut lcsr = w(RT);
    lcsr.extend(w(P2));
    lcsr.extend(w(C_SET));
    lcsr.extend([0u8; 4]);
    let locs = [
        record(
            b"LCTN",
            L_SET,
            &[sub(b"EDID", b"L\0"), kwda(&[KLOC]), sub(b"LCSR", &lcsr)].concat(),
        ),
        record(
            b"LCTN",
            L_CHILD,
            &[sub(b"EDID", b"L\0"), sub(b"PNAM", &w(L_SET))].concat(),
        ),
    ]
    .concat();
    let lcrt = record(b"LCRT", RT, &sub(b"EDID", b"T\0"));
    let stats = [
        record(b"STAT", B1, &[sub(b"EDID", b"S\0"), kwda(&[KW])].concat()),
        record(b"STAT", B2, &sub(b"EDID", b"S\0")),
        record(b"STAT", B3, &[sub(b"EDID", b"S\0"), kwda(&[KD])].concat()),
        record(b"STAT", B4, &[sub(b"EDID", b"S\0"), kwda(&[KX])].concat()),
    ]
    .concat();
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let acbs = sub(b"ACBS", &[0u8; 20]);
    let npcs = [
        record(
            b"NPC_",
            N0,
            &[sub(b"EDID", b"N\0"), acbs.clone(), sub(b"RNAM", &w(RACE))].concat(),
        ),
        record(
            b"NPC_",
            NT,
            &[
                sub(b"EDID", b"N\0"),
                acbs,
                sub(b"TPLT", &w(LV)),
                sub(b"RNAM", &w(RACE)),
            ]
            .concat(),
        ),
    ]
    .concat();
    let mut lvlo = 1u16.to_le_bytes().to_vec();
    lvlo.extend([0, 0]);
    lvlo.extend(w(N0));
    lvlo.extend([1, 0, 0, 0]);
    let lvln = record(
        b"LVLN",
        LV,
        &[
            sub(b"EDID", b"V\0"),
            sub(b"LLCT", &[1]),
            sub(b"LVLO", &lvlo),
        ]
        .concat(),
    );
    let mut pd = placed(b"REFR", PD, B3, &[]);
    pd[8..12].copy_from_slice(&matchfill::INITIALLY_DISABLED.to_le_bytes());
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
                C_SET,
                Some(L_SET),
                [
                    placed(b"REFR", P1, B1, &[]),
                    placed(b"REFR", P2, B1, &[]),
                    placed(b"REFR", P3, B2, &[sub(b"XLRT", &w(RT))]),
                    pd,
                    placed(b"ACHR", A1, NT, &[]),
                ]
                .concat(),
            ),
            interior(C_CHILD, Some(L_CHILD), placed(b"REFR", P4, B4, &[])),
            interior(C_NONE, None, placed(b"REFR", P5, B1, &[])),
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
    plugin.extend(group(0, *b"KYWD", &kws));
    plugin.extend(group(0, *b"LCRT", &lcrt));
    plugin.extend(group(0, *b"STAT", &stats));
    plugin.extend(group(0, *b"RACE", &race));
    plugin.extend(group(0, *b"NPC_", &npcs));
    plugin.extend(group(0, *b"LVLN", &lvln));
    plugin.extend(group(0, *b"QUST", &record(b"QUST", Q, &qd)));
    plugin.extend(group(0, *b"CELL", &cells));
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

const MAX: u64 = 1 << 24;

fn info(s: &Store) -> quest::QuestInfo {
    quest::QuestInfo::load(s, &key(Q), &Budget::new(MAX))
        .unwrap()
        .unwrap()
}

fn facts<'s>(s: &'s Store, ix: &Rc<MatchIndex>) -> StaticFacts<'s> {
    let mut sw = Switches::all();
    sw.state_on(560);
    StaticFacts::new_game(s, MAX)
        .with_switches(sw)
        .with_matcher(ix.clone())
}

fn search(s: &Store, ix: &Rc<MatchIndex>, list: &[Condition]) -> matchfill::Found {
    let mut f = facts(s, ix);
    f.set_owner(Some(key(Q)));
    let cx = Context {
        order: s.order(),
        plugin: 0,
    };
    let mut used = Default::default();
    matchfill::search(ix, list, cx, "test.esm", &mut f, &mut used)
}

#[test]
fn the_index_reads_bases_ref_types_disabled_flags_and_searched_aliases() {
    let s = store();
    let ix = MatchIndex::read(&s, &Budget::new(MAX));
    assert_eq!(ix.refs.len(), 7);
    let at = |k: u32| ix.refs.iter().position(|r| *r == key(k)).unwrap();
    assert_eq!(ix.by_base[&key(B1)].len(), 3);
    assert!(ix.disabled[at(PD)]);
    assert!(!ix.disabled[at(P1)]);
    // P3 by its own XLRT, P2 by the location's special reference rows.
    assert!(ix.has_ref_type(&key(P3), &key(RT)));
    assert!(ix.has_ref_type(&key(P2), &key(RT)));
    assert!(!ix.has_ref_type(&key(P1), &key(RT)));
    assert_eq!(ix.bases_by_keyword[&key(KW)], vec![key(B1)]);
    // The templated actor base is open for every keyword.
    assert_eq!(ix.open_keywords, vec![key(NT)]);
    let i = info(&s);
    assert_eq!(i.searched.len(), 7);
    assert!(i.collections.contains(&2));
}

#[test]
fn a_search_tries_each_candidate_as_the_subject_and_answers_one_none_several_or_open() {
    let s = store();
    let ix = Rc::new(MatchIndex::read(&s, &Budget::new(MAX)));
    let i = info(&s);
    // By base: one match.
    assert_eq!(search(&s, &ix, &i.searched[&0]), Ok(vec![key(P3)]));
    // By ref type: two matches, in placement order.
    assert_eq!(search(&s, &ix, &i.searched[&1]), Ok(vec![key(P2), key(P3)]));
    // By keyword and location keyword: P5 stands in no location (an
    // interior cell naming none), A1's template reaches no base with KW.
    assert_eq!(search(&s, &ix, &i.searched[&2]), Ok(vec![key(P1), key(P2)]));
    // The only match is initially disabled: open.
    assert!(search(&s, &ix, &i.searched[&3])
        .unwrap_err()
        .contains("initially disabled"));
    // Nothing narrows the search.
    assert!(search(&s, &ix, &i.searched[&4])
        .unwrap_err()
        .contains("narrows"));
    // Only a parent of P4's location holds the keyword: open.
    assert!(search(&s, &ix, &i.searched[&5])
        .unwrap_err()
        .contains("parent"));
    // An OR group does not narrow.
    assert!(search(&s, &ix, &i.searched[&6]).is_err());
}

fn alias_object(vm: &mut Vm<'_>, id: u32, ty: &str) -> usize {
    vm.world.keyed_object(
        "alias",
        &format!("{}#alias:{id}", crate::bind::record_key(&key(Q))),
        ty,
    )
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

#[test]
fn get_reference_answers_a_searched_alias_only_under_its_switch() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    host.cond.switches.state_on(560);
    let mut vm = Vm::new(&mut l, &mut host);
    vm.world.quests.scenario = quest::Scenario::NewGame;
    vm.world.keywords.records = true;
    let (a0, a1) = (
        alias_object(&mut vm, 0, "referencealias"),
        alias_object(&mut vm, 1, "referencealias"),
    );
    let get = |vm: &mut Vm<'_>, a: usize| {
        let c = call(
            "referencealias",
            "getreference",
            a,
            vec![],
            "objectreference",
        );
        vm.host.call(&c, &mut vm.world)
    };
    // Off: no reference, as before.
    assert!(matches!(get(&mut vm, a0), Reply::Undetermined));
    vm.world.quests.matcher = Some(Rc::new(MatchIndex::read(&s, &b)));
    let p3 =
        crate::data::record_object(&mut vm.world, &s, &key(P3), "objectreference", &b).unwrap();
    assert!(matches!(get(&mut vm, a0), Reply::Value(Val::Object(o)) if o == p3));
    assert!(vm.host.rules().contains(&rules::ALIAS_MATCH_CONDITIONS));
    // Two matches: open without the order switch, the first with it.
    assert!(matches!(get(&mut vm, a1), Reply::Undetermined));
    assert!(!vm.host.rules().contains(&rules::ALIAS_MATCH_ORDER));
    vm.world.quests.match_order = true;
    let p2 =
        crate::data::record_object(&mut vm.world, &s, &key(P2), "objectreference", &b).unwrap();
    assert!(matches!(get(&mut vm, a1), Reply::Value(Val::Object(o)) if o == p2));
    assert!(vm.host.rules().contains(&rules::ALIAS_MATCH_ORDER));
    assert_eq!(
        vm.world
            .quests
            .match_counts
            .get("reference alias\tseveral references match"),
        Some(&1)
    );
}

#[test]
fn a_searched_collection_counts_its_matches_and_keeps_their_order_open() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    host.cond.switches.state_on(560);
    let mut vm = Vm::new(&mut l, &mut host);
    vm.world.quests.scenario = quest::Scenario::NewGame;
    vm.world.keywords.records = true;
    vm.world.quests.collection_fills = true;
    vm.world.quests.matcher = Some(Rc::new(MatchIndex::read(&s, &b)));
    let c2 = alias_object(&mut vm, 2, "refcollectionalias");
    let c = |vm: &mut Vm<'_>, name: &str, args: Vec<Val>| {
        let x = call("refcollectionalias", name, c2, args, "int");
        vm.host.call(&x, &mut vm.world)
    };
    let n = c(&mut vm, "getcount", vec![]);
    assert!(
        matches!(n, Reply::Value(Val::Int(2))),
        "{n:?} {:?}",
        vm.world.quests.match_counts
    );
    let p1 =
        crate::data::record_object(&mut vm.world, &s, &key(P1), "objectreference", &b).unwrap();
    let p5 =
        crate::data::record_object(&mut vm.world, &s, &key(P5), "objectreference", &b).unwrap();
    // The order is not established: GetAt and a Find that finds are open;
    // a Find that does not find answers -1.
    assert!(matches!(
        c(&mut vm, "getat", vec![Val::Int(0)]),
        Reply::Undetermined
    ));
    assert!(matches!(
        c(&mut vm, "find", vec![Val::Object(p1)]),
        Reply::Undetermined
    ));
    assert!(matches!(
        c(&mut vm, "find", vec![Val::Object(p5)]),
        Reply::Value(Val::Int(-1))
    ));
    // AL1 found the order not fixed: the order switch does not answer it
    // (`quest_collection_search_order_al1_v1`).
    vm.world.quests.match_order = true;
    assert!(matches!(
        c(&mut vm, "getat", vec![Val::Int(0)]),
        Reply::Undetermined
    ));
    assert!(vm
        .host
        .rules()
        .contains(&rules::COLLECTION_SEARCH_ORDER_AL1));
}
