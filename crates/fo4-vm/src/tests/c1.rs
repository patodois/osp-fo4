//! C1's readings (results/c1-windows-2026-12-05.json; `spec/conditions.md`
//! and `spec/items.md`, C1) over synthetic plugins (no game data): the
//! condition functions and natives C1 measured, each behind its switch and
//! off by default, the inventory readings, the pending variant found after
//! the data, and function 391's named placeholder.
use super::condstate as cs;
use super::it1;
use super::quest::key;
use crate::{
    avstore::Holder,
    cond::{eval_one, Switches, Truth, C1},
    invstore::{self, Inventories, MaxCountOpen, Readings, Used},
    keyword,
    quest::{QuestHost, RunFacts},
    rules, runstate, track, Reply, Val, Vm,
};
use fo4_core::Budget;

/// The state step's switches with C1's on.
fn c1_all() -> Switches {
    let mut s = cs::state_all();
    s.c1 = C1 {
        rank_not_member: true,
        place_current: true,
        location_parents: true,
        keywords_base_form: true,
    };
    s
}

#[test]
fn c1s_switches_are_taken_off_the_command_line_and_named_in_the_census() {
    let mut a: Vec<String> = [
        "--x",
        "--faction-rank-not-member",
        "--cond-fn-359-parents",
        "--cond-fn-359",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let c = C1::take(&mut a);
    assert_eq!(a, vec!["--x".to_string(), "--cond-fn-359".to_string()]);
    assert!(c.rank_not_member && c.location_parents);
    assert!(!c.place_current && !c.keywords_base_form);
    assert_eq!(c.census_lines().len(), 2);
    assert!(C1::default().census_lines().is_empty());
    assert!(c
        .census_lines()
        .iter()
        .all(|l| l.contains("(C1, measured)")));
    // The inventory readings.
    let mut a: Vec<String> = [
        "--item-weapon-own-ammo",
        "--item-template-inventory-own",
        "--item-list-max-count",
        "--item-list-max-count-open",
        "first-gave",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let r = Readings::take(&mut a).unwrap();
    assert!(a.is_empty());
    assert!(r.own_ammo && r.template_inventory_own && r.max_count);
    assert_eq!(r.max_count_open, Some(MaxCountOpen::FirstGave));
    assert_eq!(r.words(), 5);
    let lines = r.census_lines();
    assert_eq!(lines.len(), 4);
    assert!(lines
        .iter()
        .any(|l| l.contains("found after C1's data, refuted by AM1")));
}

#[test]
fn function_73_gives_minus_2_for_a_faction_not_listed_only_with_its_switch() {
    let s = cs::store();
    let c = cs::cx(&s);
    let mut off = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(cs::state_all());
    let (t, _) = eval_one(&cs::ctda(73, -2.0, cs::F3, 2, cs::A1), c, "t", &mut off);
    assert_eq!(
        cs::why(&t),
        "not in the faction: the value for no membership is not established"
    );
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(c1_all());
    let mut is =
        |v: f32, fac: u32, who: u32| eval_one(&cs::ctda(73, v, fac, 2, who), c, "t", &mut f);
    let (t, used) = is(-2.0, cs::F3, cs::A1);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::FACTION_RANK_NOT_MEMBER_C1));
    // A listed rank, -1 included, is as stored.
    let (t, used) = is(-1.0, cs::F2, cs::A1);
    assert_eq!(t, Truth::True);
    assert!(!used.contains(rules::FACTION_RANK_NOT_MEMBER_C1));
    assert_eq!(is(2.0, cs::F1, cs::A1).0, Truth::True);
    // A templated base stays open.
    assert!(matches!(is(-2.0, cs::F3, cs::AT).0, Truth::Undetermined(_)));
}

#[test]
fn under_a_run_minus_2_holds_only_where_the_run_did_not_touch_the_membership() {
    let s = cs::store();
    let mut world = crate::World::default();
    let a1k = cs::rk(cs::A1);
    // The run removed A1 from F3 (after adding it): not the records' -2.
    world
        .runstate
        .faction_changes
        .insert((a1k.clone(), cs::rk(cs::F3)), false);
    world.runstate.factions = true;
    let mut h = QuestHost::new(&s, cs::MAX);
    h.cond.switches = c1_all();
    let mut rf = RunFacts::of(&h, &mut world, None, None);
    let c = cs::cx(&s);
    let (t, _) = eval_one(&cs::ctda(73, -2.0, cs::F3, 2, cs::A1), c, "t", &mut rf);
    assert!(matches!(t, Truth::Undetermined(_)));
    // A faction the run never touched: -2.
    let (t, used) = eval_one(&cs::ctda(73, -2.0, cs::F1, 2, cs::A2), c, "t", &mut rf);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::FACTION_RANK_NOT_MEMBER_C1));
}

#[test]
fn get_faction_rank_gives_minus_2_for_a_faction_not_listed_with_its_switch() {
    let s = cs::store();
    let b = Budget::new(cs::MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, cs::MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let obj = |w: &mut crate::World, id: u32, ty: &str| {
        crate::data::record_object(w, &s, &key(id), ty, &b).unwrap()
    };
    let a1 = obj(w, cs::A1, "actor");
    let at = obj(w, cs::AT, "actor");
    let f1 = Val::Object(obj(w, cs::F1, "faction"));
    let f3 = Val::Object(obj(w, cs::F3, "faction"));
    let rank = |o: usize, f: &Val| cs::call("actor", "getfactionrank", o, vec![f.clone()]);
    let int = |r: Option<Reply>| match r {
        Some(Reply::Value(Val::Int(n))) => Some(n),
        _ => None,
    };
    w.runstate.factions = true;
    w.runstate.faction_rank_native = true;
    assert!(runstate::native(&s, cs::MAX, &rank(a1, &f3), w).is_none());
    w.runstate.rank_not_member = true;
    assert_eq!(
        int(runstate::native(&s, cs::MAX, &rank(a1, &f3), w)),
        Some(-2)
    );
    assert!(w.runstate.used.contains(&rules::FACTION_RANK_NOT_MEMBER_C1));
    assert_eq!(
        int(runstate::native(&s, cs::MAX, &rank(a1, &f1), w)),
        Some(2)
    );
    // Removed by the run: not the records' answer.
    let rm = cs::call("actor", "removefromfaction", a1, vec![f1.clone()]);
    assert!(runstate::native(&s, cs::MAX, &rm, w).is_some());
    assert!(runstate::native(&s, cs::MAX, &rank(a1, &f1), w).is_none());
    // A templated base stays open.
    assert!(runstate::native(&s, cs::MAX, &rank(at, &f3), w).is_none());
}

#[test]
fn functions_67_and_359_read_where_the_run_placed_an_actor_and_not_its_record() {
    let s = cs::store();
    let c = cs::cx(&s);
    // New game, the switch on: a placed actor is open; the record place
    // is not read.
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(c1_all());
    for (fun, p) in [(67, cs::C1), (359, cs::L_BELOW)] {
        let (t, _) = eval_one(&cs::ctda(fun, 1.0, p, 2, cs::A1), c, "t", &mut f);
        assert_eq!(cs::why(&t), crate::cond::AI_PLACED, "{fun}");
    }
    // Off: the record's place, as before.
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(cs::state_all());
    let (t, _) = eval_one(&cs::ctda(67, 1.0, cs::C1, 2, cs::A1), c, "t", &mut f);
    assert_eq!(t, Truth::True);
    // A run that placed the actor (the caller's assumed move into the
    // exterior cell): where the run put it.
    let mut world = crate::World::default();
    world.place.sw.placed = true;
    world.place.sw.actors = true;
    world.place.actor_moves.push(track::ActorMove {
        t: 0.0,
        actor: key(cs::A1),
        space: key(cs::WRLD),
        pos: [1000.0, 1000.0, 0.0],
    });
    let mut h = QuestHost::new(&s, cs::MAX);
    h.cond.switches = c1_all();
    let mut rf = RunFacts::of(&h, &mut world, None, None);
    let (t, used) = eval_one(&cs::ctda(67, 1.0, cs::CX, 2, cs::A1), c, "t", &mut rf);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::PLACE_CURRENT_C1));
    assert_eq!(
        eval_one(&cs::ctda(67, 0.0, cs::C1, 2, cs::A1), c, "t", &mut rf).0,
        Truth::True
    );
    assert_eq!(
        eval_one(&cs::ctda(359, 1.0, cs::L_OTHER, 2, cs::A1), c, "t", &mut rf).0,
        Truth::True
    );
    // Another actor the run did not place stays open.
    let (t, _) = eval_one(&cs::ctda(67, 1.0, cs::C1, 2, cs::A2), c, "t", &mut rf);
    assert_eq!(cs::why(&t), crate::cond::AI_PLACED);
}

#[test]
fn function_359_counts_the_parent_and_the_grandparent_and_leaves_further_up_open() {
    let s = cs::store();
    let c = cs::cx(&s);
    // The actor in C1 (location L_BELOW; parents L_TOP, L_ROOT, L_GREAT),
    // read at its record place: the place switch is off here.
    let mut sw = c1_all();
    sw.c1.place_current = false;
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(sw);
    let mut is = |v: f32, l: u32| eval_one(&cs::ctda(359, v, l, 2, cs::A1), c, "t", &mut f);
    assert_eq!(is(1.0, cs::L_BELOW).0, Truth::True);
    let (t, used) = is(1.0, cs::L_TOP);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::LOCATION_PARENTS_C1));
    assert_eq!(is(1.0, cs::L_ROOT).0, Truth::True);
    assert_eq!(
        cs::why(&is(1.0, cs::L_GREAT).0),
        crate::condstate::ABOVE_GRANDPARENT
    );
    assert_eq!(is(0.0, cs::L_OTHER).0, Truth::True);
    // Off: a parent is open, as before.
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(cs::state_all());
    let (t, _) = eval_one(&cs::ctda(359, 1.0, cs::L_TOP, 2, cs::A1), c, "t", &mut f);
    assert!(matches!(t, Truth::Undetermined(_)));
}

#[test]
fn function_391_is_a_named_placeholder_an_assumption_still_answers() {
    let s = cs::store();
    let c = cs::cx(&s);
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX);
    let (t, _) = eval_one(&cs::ctda(391, 1.0, 0, 0, 0), c, "t", &mut f);
    assert_eq!(cs::why(&t), crate::cond::NOT_EVALUATED);
    let mut f = crate::cond::StaticFacts::new_game(&s, cs::MAX).with_switches(cs::state_all());
    let (t, used) = eval_one(&cs::ctda(391, 1.0, 0, 0, 0), c, "t", &mut f);
    assert_eq!(cs::why(&t), crate::cond::FIRST_PERSON);
    assert!(!used.contains(rules::COND_FN_391_FIRST_PERSON));
    assert!(rules::ALL.contains(&rules::COND_FN_391_FIRST_PERSON));
    assert_eq!(
        rules::status(rules::COND_FN_391_FIRST_PERSON),
        Some("pending")
    );
}

#[test]
fn has_keyword_on_an_actor_base_answers_its_own_keywords_without_its_races() {
    let s = cs::store();
    let b = Budget::new(cs::MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, cs::MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let obj = |w: &mut crate::World, id: u32, ty: &str| {
        crate::data::record_object(w, &s, &key(id), ty, &b).unwrap()
    };
    let a1 = obj(w, cs::A1, "actor");
    let n1 = obj(w, cs::N1, "actorbase");
    let nt = obj(w, cs::NT, "actorbase");
    let [kw, race, none] =
        [cs::KW, cs::KW_RACE, cs::KW_NONE].map(|k| Val::Object(obj(w, k, "keyword")));
    let has = |w: &mut crate::World, script: &str, o: usize, k: &Val| match keyword::native(
        &s,
        cs::MAX,
        &cs::call(script, "haskeyword", o, vec![k.clone()]),
        w,
    ) {
        Some(Reply::Value(Val::Bool(v))) => Some(v),
        _ => None,
    };
    w.keywords.records = true;
    // On a reference the race's keywords count (as before).
    assert_eq!(has(w, "objectreference", a1, &race), Some(true));
    // On a base: not answered without the switch.
    assert_eq!(has(w, "form", n1, &kw), None);
    w.keywords.base_form = true;
    assert_eq!(has(w, "form", n1, &kw), Some(true));
    assert_eq!(has(w, "form", n1, &race), Some(false));
    assert_eq!(has(w, "form", n1, &none), Some(false));
    assert!(w.keywords.used.contains(&rules::KEYWORD_BASE_FORM_C1));
    // A templated base: an absent keyword stays open.
    assert_eq!(has(w, "form", nt, &none), None);
    // The reference is unchanged by the switch.
    assert_eq!(has(w, "objectreference", a1, &race), Some(true));
}

fn own_ammo() -> Readings {
    Readings {
        own_ammo: true,
        ..Readings::default()
    }
}

fn count(
    s: &fo4_plugin::typed::Store,
    m: &mut Inventories,
    who: &Holder,
    item: u32,
    used: &mut Used,
) -> Result<i64, &'static str> {
    let mut a = it1::avs();
    m.count(s, it1::MAX, who, &it1::rk(item), Some(&mut a), used)
}

#[test]
fn a_weapon_added_directly_or_by_a_list_opens_its_own_ammo_and_a_melee_one_none() {
    let s = it1::store();
    let mut used = Used::new();
    let mut a = it1::avs();
    let p = Holder::Player;
    // Off: as before (a direct weapon brings nothing).
    let mut m = it1::model(None, Readings::default());
    m.add(
        &s,
        it1::MAX,
        &p,
        &key(it1::W_GUN),
        1,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(count(&s, &mut m, &p, it1::AM, &mut used), Ok(0));
    // Direct: the weapon, and its own ammo's count open; other ammo known.
    let mut m = it1::model(None, own_ammo());
    m.add(
        &s,
        it1::MAX,
        &p,
        &key(it1::W_GUN),
        1,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(count(&s, &mut m, &p, it1::W_GUN, &mut used), Ok(1));
    assert_eq!(
        count(&s, &mut m, &p, it1::AM, &mut used),
        Err(invstore::OWN_AMMO)
    );
    assert_eq!(count(&s, &mut m, &p, it1::AM2, &mut used), Ok(0));
    assert!(used.contains(rules::INVENTORY_WEAPON_OWN_AMMO_C1));
    // AM1 refuted it (the list's kind came, not the weapon's own).
    assert_eq!(
        rules::status(rules::INVENTORY_WEAPON_OWN_AMMO_C1),
        Some("refuted")
    );
    // The caller's count stands.
    m.set_count(
        &s,
        it1::MAX,
        &p,
        &it1::rk(it1::AM),
        5,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(count(&s, &mut m, &p, it1::AM, &mut used), Ok(5));
    // By a list.
    let got = it1::give(
        &s,
        &mut it1::model(None, own_ammo()),
        it1::L_GUN,
        &[it1::W_GUN, it1::AM, it1::AM2],
        &mut used,
    );
    assert_eq!(got, vec![Ok(1), Err(invstore::OWN_AMMO), Ok(0)]);
    // Melee (no ammo in DNAM): none, directly or listed.
    let got = it1::give(
        &s,
        &mut it1::model(None, own_ammo()),
        it1::L_WP,
        &[it1::W1, it1::AM, it1::AM2],
        &mut used,
    );
    assert_eq!(got, vec![Ok(1), Ok(0), Ok(0)]);
    // A templated weapon: its ammo is not read, every ammo count opens.
    let mut m = it1::model(None, own_ammo());
    m.add(
        &s,
        it1::MAX,
        &p,
        &key(it1::W_TPL),
        1,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(
        count(&s, &mut m, &p, it1::AM2, &mut used),
        Err(invstore::OWN_AMMO_UNREAD)
    );
    // With IT1's listed-weapon reading on too, the own ammo replaces it.
    let both = Readings {
        weapon_ammo: true,
        own_ammo: true,
        ..Readings::default()
    };
    let got = it1::give(
        &s,
        &mut it1::model(None, both),
        it1::L_GUN,
        &[it1::AM, it1::AM2],
        &mut used,
    );
    assert_eq!(got, vec![Err(invstore::OWN_AMMO), Ok(0)]);
    // A weapon the holder's record gives: open, named untested.
    let r = Holder::Ref(key(it1::R_GUN));
    let mut m = it1::model(None, own_ammo());
    assert_eq!(count(&s, &mut m, &r, it1::W_GUN, &mut used), Ok(1));
    assert_eq!(
        count(&s, &mut m, &r, it1::AM, &mut used),
        Err(invstore::OWN_AMMO_START)
    );
    // The two-draws amount stays a pending rule with no switch.
    assert!(rules::ALL.contains(&rules::INVENTORY_WEAPON_AMMO_TWO_DRAWS));
    assert_eq!(
        rules::status(rules::INVENTORY_WEAPON_AMMO_TWO_DRAWS),
        Some("pending")
    );
}

#[test]
fn a_templated_base_with_the_inventory_bit_holds_its_own_entries_and_others_are_open() {
    let s = it1::store();
    let mut used = Used::new();
    let mut a = it1::avs();
    let who = Holder::Ref(key(it1::A_INV));
    let on = Readings {
        template_inventory_own: true,
        ..Readings::default()
    };
    // Off, and with IT1's reading alone: as before.
    let mut m = it1::model(None, Readings::default());
    assert_eq!(
        count(&s, &mut m, &who, it1::M2, &mut used),
        Err(invstore::TEMPLATED)
    );
    let it1_only = Readings {
        template_own: true,
        ..Readings::default()
    };
    let mut m = it1::model(None, it1_only);
    assert_eq!(
        count(&s, &mut m, &who, it1::M2, &mut used),
        Err(invstore::TEMPLATED_INVENTORY)
    );
    // On: its own entry; the template's and any other form open.
    let mut m = it1::model(None, on);
    assert_eq!(count(&s, &mut m, &who, it1::M2, &mut used), Ok(1));
    assert!(used.contains(rules::INVENTORY_TEMPLATE_INVENTORY_OWN_C1));
    assert_eq!(
        count(&s, &mut m, &who, it1::M1, &mut used),
        Err(invstore::TEMPLATE_OTHERS)
    );
    assert_eq!(
        count(&s, &mut m, &who, it1::ONE, &mut used),
        Err(invstore::TEMPLATE_OTHERS)
    );
    assert_eq!(
        m.carried_weight(&s, it1::MAX, &who, Some(&mut a), &mut used),
        Err(invstore::TEMPLATE_OTHERS)
    );
    assert_eq!(
        m.is_worn(
            &s,
            it1::MAX,
            &who,
            &it1::rk(it1::ONE),
            Some(&mut a),
            &mut used
        ),
        Err(invstore::TEMPLATE_OTHERS)
    );
    // The caller's count stands; RemoveAllItems carries the open forms.
    m.set_count(
        &s,
        it1::MAX,
        &who,
        &it1::rk(it1::ONE),
        2,
        Some(&mut a),
        &mut used,
    );
    assert_eq!(count(&s, &mut m, &who, it1::ONE, &mut used), Ok(2));
    m.remove_all(
        &s,
        it1::MAX,
        &who,
        Some(&Holder::Player),
        Some(&mut a),
        &mut used,
    );
    let p = Holder::Player;
    assert_eq!(count(&s, &mut m, &p, it1::ONE, &mut used), Ok(12));
    assert_eq!(count(&s, &mut m, &p, it1::M2, &mut used), Ok(1));
    assert_eq!(
        count(&s, &mut m, &p, it1::M1, &mut used),
        Err(invstore::TEMPLATE_OTHERS)
    );
    // The bit's reading leaves a base without it to IT1's.
    let mut m = it1::model(None, on);
    assert_eq!(
        count(
            &s,
            &mut m,
            &Holder::Ref(key(it1::A_OWN)),
            it1::M2,
            &mut used
        ),
        Err(invstore::TEMPLATED)
    );
}

#[test]
fn first_gave_keeps_the_first_entries_that_gave_in_record_order() {
    let s = it1::store();
    let fg = Readings {
        max_count_open: Some(MaxCountOpen::FirstGave),
        ..it1::all_lists()
    };
    let mut used = Used::new();
    let mut kinds = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let mut m = it1::model(Some(seed), fg);
        let got = it1::give(&s, &mut m, it1::L_MAXN, &[it1::M1, it1::M2], &mut used);
        let (m1, m2) = (got[0].unwrap(), got[1].unwrap());
        assert_eq!(m1 + m2, 1);
        // The nested list's entry gave: it comes first and is kept.
        let gave = m.draws.iter().any(|d| {
            d.contains("roll") && d.ends_with(&format!(": something ({})", invstore::SOURCE_WORDS))
        });
        assert_eq!(m1 == 1, gave, "{seed}");
        assert!(!m.draws.iter().any(|d| d.contains("max count")));
        kinds.insert(m1);
    }
    assert_eq!(kinds.len(), 2);
    assert!(used.contains(rules::INVENTORY_MAX_COUNT_FIRST_GAVE));
    // AM1 refuted it as written (lists with a nested entry of count 2 or
    // 3); it holds, measured, within INVENTORY_MAX_COUNT_FIRST_GAVE_AM1.
    assert!(!rules::ALL.contains(&rules::INVENTORY_MAX_COUNT_FIRST_GAVE));
    assert_eq!(
        rules::status(rules::INVENTORY_MAX_COUNT_FIRST_GAVE),
        Some("refuted")
    );
    // A weapon whose own ammo is open still gave something (cap-after and
    // first-gave alike).
    for v in [MaxCountOpen::FirstGave, MaxCountOpen::CapAfter] {
        let r = Readings {
            max_count_open: Some(v),
            own_ammo: true,
            ..it1::all_lists()
        };
        let mut m = it1::model(Some(3), r);
        let got = it1::give(
            &s,
            &mut m,
            it1::L_GUNM,
            &[it1::W_GUN, it1::M2, it1::AM],
            &mut used,
        );
        assert_eq!(got[0].unwrap() + got[1].unwrap(), 1, "{v:?}");
        if v == MaxCountOpen::FirstGave {
            assert_eq!(got, vec![Ok(1), Ok(0), Err(invstore::OWN_AMMO)]);
        }
    }
}

#[test]
fn the_c1_rules_are_supported_and_cite_the_result_file() {
    for r in rules::MEASURED_C1 {
        assert!(rules::MEASURED.contains(&r), "{r}");
        assert!(!rules::ALL.contains(&r), "{r}");
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r} has no row"));
        let cols: Vec<&str> = row.split('\t').collect();
        assert!(matches!(cols[5], "supported" | "observed"), "{r}");
        assert!(cols[6].contains("c1-windows-2026-12-05.json"), "{r}");
    }
    for r in [
        rules::INVENTORY_WEAPON_AMMO_TWO_DRAWS,
        rules::INVENTORY_MAX_COUNT_FIRST_GAVE,
    ] {
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap();
        assert!(row.to_lowercase().contains("found after the data"), "{r}");
    }
}
