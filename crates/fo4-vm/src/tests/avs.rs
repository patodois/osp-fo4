//! The actor-value store (`crate::avstore`), its record readers
//! (`fo4_plugin::stats`), condition functions 14 and 80 and the
//! actor-value and level natives over a synthetic plugin (no game data).
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{self, ActorValues, Holder, Role, Used},
    cond::{eval_one, StaticFacts, Truth},
    quest::QuestHost,
    rules, runstate, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{
    actor::Context,
    condition::Ctda,
    stats::{self, ActorLevel, ActorValueInfo},
    typed::Store,
};

const HP: u32 = 0x900;
const AP: u32 = 0x901;
const CW: u32 = 0x902;
const STR: u32 = 0x903;
const END: u32 = 0x904;
const AGI: u32 = 0x905;
/// No property list holds it; its NAM0 is 100.
const OTHER: u32 = 0x906;
/// The race's list holds 3, REL's 2.
const RACED: u32 = 0x907;
/// An AVIF without NAM0.
const BARE: u32 = 0x908;
const RACE: u32 = 0x910;
/// The player's base: level 1, each attribute 1.
const PB: u32 = 0x920;
/// Level relative to the player: 1.5 times, at least 2, at most 10.
const REL: u32 = 0x921;
/// Templated on PB.
const TPL: u32 = 0x922;
/// A PRPS of 7 bytes.
const BAD: u32 = 0x923;
const CELL: u32 = 0x930;
const A_REL: u32 = 0x931;
const A_TPL: u32 = 0x932;
const R_OBJ: u32 = 0x933;
/// Level relative to the player: 0.75 times, bounds 0 and 0 (as written).
const REL750: u32 = 0x924;
const A_REL750: u32 = 0x934;
const STAT: u32 = 0x940;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn prps(pairs: &[(u32, f32)]) -> Vec<u8> {
    let mut d = Vec::new();
    for (k, v) in pairs {
        d.extend(k.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    sub(b"PRPS", &d)
}
fn acbs(flags: u32, level: u16, min: u16, max: u16) -> Vec<u8> {
    let mut d = flags.to_le_bytes().to_vec();
    d.extend(0u16.to_le_bytes());
    d.extend(level.to_le_bytes());
    d.extend(min.to_le_bytes());
    d.extend(max.to_le_bytes());
    d.extend([0u8; 8]);
    sub(b"ACBS", &d)
}
fn avif(id: u32, nam0: Option<f32>) -> Vec<u8> {
    let mut d = sub(b"EDID", b"AV\0");
    if let Some(v) = nam0 {
        d.extend(sub(b"NAM0", &v.to_le_bytes()));
    }
    d.extend(sub(b"AVFL", &w(0)));
    record(b"AVIF", id, &d)
}

fn store() -> Store {
    let avifs = [
        avif(HP, Some(0.0)),
        avif(AP, Some(0.0)),
        avif(CW, Some(0.0)),
        avif(STR, Some(0.0)),
        avif(END, Some(0.0)),
        avif(AGI, Some(0.0)),
        avif(OTHER, Some(100.0)),
        avif(RACED, Some(0.0)),
        avif(BARE, None),
    ]
    .concat();
    let race = record(
        b"RACE",
        RACE,
        &[sub(b"EDID", b"R\0"), prps(&[(HP, 40.0), (RACED, 3.0)])].concat(),
    );
    let npcs = [
        record(
            b"NPC_",
            PB,
            &[
                sub(b"EDID", b"P\0"),
                acbs(0, 1, 0, 0),
                sub(b"RNAM", &w(RACE)),
                prps(&[(HP, 40.0), (STR, 1.0), (END, 1.0), (AGI, 1.0)]),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            REL,
            &[
                sub(b"EDID", b"N\0"),
                acbs(stats::LEVEL_RELATIVE, 1500, 2, 10),
                sub(b"RNAM", &w(RACE)),
                prps(&[(STR, 4.0), (RACED, 2.0)]),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            REL750,
            &[
                sub(b"EDID", b"Q\0"),
                acbs(stats::LEVEL_RELATIVE, 750, 0, 0),
                sub(b"RNAM", &w(RACE)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            TPL,
            &[
                sub(b"EDID", b"T\0"),
                acbs(0, 5, 0, 0),
                sub(b"TPLT", &w(PB)),
                sub(b"RNAM", &w(RACE)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            BAD,
            &[
                sub(b"EDID", b"B\0"),
                acbs(0, 1, 0, 0),
                sub(b"RNAM", &w(RACE)),
                sub(b"PRPS", &[0; 7]),
            ]
            .concat(),
        ),
    ]
    .concat();
    let refs = [
        record(b"ACHR", A_REL, &sub(b"NAME", &w(REL))),
        record(b"ACHR", A_TPL, &sub(b"NAME", &w(TPL))),
        record(b"ACHR", A_REL750, &sub(b"NAME", &w(REL750))),
        record(b"REFR", R_OBJ, &sub(b"NAME", &w(STAT))),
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
    hedr.extend(20u32.to_le_bytes());
    hedr.extend(0x990u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    plugin.extend(group(0, *b"AVIF", &avifs));
    plugin.extend(group(0, *b"RACE", &race));
    plugin.extend(group(0, *b"NPC_", &npcs));
    plugin.extend(group(
        0,
        *b"STAT",
        &record(b"STAT", STAT, &sub(b"EDID", b"S\0")),
    ));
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

/// The store on, the six roles named, the player's base PB.
fn avs(s: &Store, used: &mut Used) -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    for (r, id) in [
        (Role::Health, HP),
        (Role::ActionPoints, AP),
        (Role::CarryWeight, CW),
        (Role::Strength, STR),
        (Role::Endurance, END),
        (Role::Agility, AGI),
    ] {
        a.roles.insert(r, rk(id));
    }
    a.player_base = Some(key(PB));
    a.player_level = Some(a.start_level(s, 1 << 24, used).unwrap());
    a
}

#[test]
fn the_readers_take_prps_pairs_avif_words_and_the_acbs_level_words() {
    let s = store();
    let b = Budget::new(1 << 24);
    let (r, p) = s.raw_with_plugin(&key(REL), &b).unwrap().unwrap();
    let ps = stats::properties(&r, s.order(), p, &b).unwrap().unwrap();
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[0].actor_value, Some(key(STR)));
    assert_eq!(ps[0].value, 4.0);
    let l = ActorLevel::decode(&r, s.order(), p).unwrap().unwrap();
    assert!(l.relative());
    assert_eq!((l.level, l.calc_min, l.calc_max), (1500, 2, 10));
    assert_eq!(l.race, Some(key(RACE)));
    assert_eq!(l.template, None);
    let (t, tp) = s.raw_with_plugin(&key(TPL), &b).unwrap().unwrap();
    let tl = ActorLevel::decode(&t, s.order(), tp).unwrap().unwrap();
    assert!(!tl.relative());
    assert_eq!(tl.template, Some(key(PB)));
    // A PRPS that is not pairs of 8 bytes is refused; none is `None`.
    let (bad, bp) = s.raw_with_plugin(&key(BAD), &b).unwrap().unwrap();
    assert!(stats::properties(&bad, s.order(), bp, &b).is_err());
    assert!(stats::properties(&t, s.order(), tp, &b).unwrap().is_none());
    let other = s.raw(&key(OTHER), &b).unwrap().unwrap();
    let i = ActorValueInfo::decode(&other).unwrap();
    assert_eq!((i.default, i.flags, i.kind), (Some(100.0), Some(0), None));
    let bare = s.raw(&key(BARE), &b).unwrap().unwrap();
    assert_eq!(ActorValueInfo::decode(&bare).unwrap().default, None);
    // The wrong record type is refused.
    assert!(ActorValueInfo::decode(&r).is_err());
    assert!(ActorLevel::decode(&other, s.order(), 0).is_err());
}

#[test]
fn the_players_derived_values_follow_e1_and_name_the_measured_rules() {
    let s = store();
    let max = 1 << 24;
    let mut used = Used::new();
    let mut a = avs(&s, &mut used);
    assert_eq!(a.player_level, Some(1));
    assert!(used.contains(rules::AV_LEVEL_RECORD));
    let p = Holder::Player;
    let mut used = Used::new();
    // Level 1, each attribute 1: 80 + 5, 60 + 10, 200 + 10.
    assert_eq!(a.value(&s, max, &p, &rk(HP), &mut used), Ok(85.0));
    assert_eq!(a.value(&s, max, &p, &rk(AP), &mut used), Ok(70.0));
    assert_eq!(a.value(&s, max, &p, &rk(CW), &mut used), Ok(210.0));
    for r in [
        rules::AV_PLAYER_HEALTH_E1,
        rules::AV_PLAYER_ACTION_POINTS_E1,
        rules::AV_PLAYER_CARRY_WEIGHT_E1,
    ] {
        assert!(used.contains(r), "{r}");
    }
    assert!(!used.contains(rules::AV_DERIVED_OUTSIDE_E1));
    // Level 10, Endurance 5: 80 + 25 + 9 * (2.5 + 2.5).
    a.player_level = Some(10);
    a.set_base(&p, &rk(END), 5.0);
    assert_eq!(a.value(&s, max, &p, &rk(HP), &mut used), Ok(150.0));
    assert_eq!(
        avstore::e1(Role::Health, 10.0, 5.0),
        Some(150.0),
        "the function the tests and the store share"
    );
    // Damage taken off health: the value is the maximum less it.
    a.damage(&p, &rk(HP), 30.0);
    assert_eq!(a.value(&s, max, &p, &rk(HP), &mut used), Ok(120.0));
    a.restore(&p, &rk(HP), 100.0);
    assert_eq!(a.value(&s, max, &p, &rk(HP), &mut used), Ok(150.0));
    // Outside E1's range the formula still answers, under the pending rule.
    let mut used = Used::new();
    a.player_level = Some(60);
    assert_eq!(
        a.value(&s, max, &p, &rk(HP), &mut used),
        Ok((80.0 + 25.0 + 59.0 * 5.0) as f32)
    );
    assert!(used.contains(rules::AV_DERIVED_OUTSIDE_E1));
    // A damaged attribute, or a derived value of another actor, or the
    // base of a derived value: not measured.
    a.player_level = Some(1);
    a.damage(&p, &rk(AGI), 1.0);
    assert!(a.value(&s, max, &p, &rk(AP), &mut used).is_err());
    let rel = Holder::Ref(key(A_REL));
    assert_eq!(
        a.value(&s, max, &rel, &rk(HP), &mut used),
        Err(avstore::NOT_PLAYER)
    );
    assert!(a.base_value(&s, max, &p, &rk(CW), &mut used).is_err());
    // Endurance 5 from the set above, Agility damaged.
    let line = avstore::player_line(&mut a, &s, max);
    assert_eq!(
        line,
        "actor values (debug, the store's answer, not the game's HUD): level 1, health 105, action-points ?, carry-weight 210"
    );
}

#[test]
fn other_values_come_from_the_property_lists_else_the_avif_default() {
    let s = store();
    let max = 1 << 24;
    let mut used = Used::new();
    let mut a = avs(&s, &mut used);
    let rel = Holder::Ref(key(A_REL));
    let mut used = Used::new();
    // The race's 3 and the base's 2, summed.
    assert_eq!(a.value(&s, max, &rel, &rk(RACED), &mut used), Ok(5.0));
    assert!(used.contains(rules::AV_BASE_RECORDS));
    assert!(!used.contains(rules::AV_BASE_AVIF_DEFAULT));
    // An actor's listed attribute: AV1 read the sum plus 4 from a source
    // not identified; only its own switch answers it.
    assert_eq!(
        a.value(&s, max, &rel, &rk(STR), &mut used),
        Err(avstore::NPC_ATTRIBUTE)
    );
    a.npc_plus_four = true;
    assert_eq!(a.value(&s, max, &rel, &rk(STR), &mut used), Ok(8.0));
    assert!(used.contains(rules::AV_NPC_ATTRIBUTES_PLUS_FOUR));
    // The player's attributes are the listed sum (AV1 agreed).
    assert_eq!(
        a.value(&s, max, &Holder::Player, &rk(STR), &mut used),
        Ok(1.0)
    );
    a.npc_plus_four = false;
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(100.0));
    assert!(used.contains(rules::AV_BASE_AVIF_DEFAULT));
    assert!(a.value(&s, max, &rel, &rk(BARE), &mut used).is_err());
    // SetValue, DamageValue, RestoreValue; an unmodelled change opens it
    // until the next SetValue.
    a.set_base(&rel, &rk(OTHER), 50.0);
    a.damage(&rel, &rk(OTHER), 20.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(30.0));
    assert_eq!(a.base_value(&s, max, &rel, &rk(OTHER), &mut used), Ok(50.0));
    a.restore(&rel, &rk(OTHER), 5.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(35.0));
    // AV1: ModValue moves the modifier (value and maximum), not the base; a
    // set keeps modifier and damage (set 60 after +7 gives a maximum of 67).
    a.modify(&rel, &rk(OTHER), 7.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(42.0));
    assert_eq!(a.base_value(&s, max, &rel, &rk(OTHER), &mut used), Ok(50.0));
    a.restore(&rel, &rk(OTHER), 100.0);
    a.set_base(&rel, &rk(OTHER), 60.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(67.0));
    assert!(used.contains(rules::AV_VALUE_LAYERS));
    a.modify(&rel, &rk(OTHER), -7.0);
    // An undetermined change opens it until the next set.
    a.open(&rel, &rk(OTHER));
    assert!(a.value(&s, max, &rel, &rk(OTHER), &mut used).is_err());
    a.set_base(&rel, &rk(OTHER), 7.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(7.0));
    a.damage(&rel, &rk(OTHER), 15.0);
    assert_eq!(a.value(&s, max, &rel, &rk(OTHER), &mut used), Ok(-8.0));
    // A templated base, a placed object and a non-record are refused.
    let tpl = Holder::Ref(key(A_TPL));
    assert!(a.value(&s, max, &tpl, &rk(STR), &mut used).is_err());
    assert!(a
        .value(&s, max, &Holder::Ref(key(R_OBJ)), &rk(STR), &mut used)
        .is_err());
    assert!(a
        .value(&s, max, &Holder::Ref(key(0x999)), &rk(STR), &mut used)
        .is_err());
}

#[test]
fn levels_are_the_players_state_or_the_base_words_relative_ones_clamped() {
    let s = store();
    let max = 1 << 24;
    let mut used = Used::new();
    let mut a = avs(&s, &mut used);
    let rel = Holder::Ref(key(A_REL));
    let mut used = Used::new();
    // 1.5 times the player's level, at least 2, at most 10.
    a.player_level = Some(4);
    assert_eq!(a.level(&s, max, &rel, &mut used), Ok(6));
    assert!(used.contains(rules::AV_LEVEL_RELATIVE));
    a.player_level = Some(8);
    assert_eq!(a.level(&s, max, &rel, &mut used), Ok(10));
    a.player_level = Some(1);
    assert!(
        a.level(&s, max, &rel, &mut used).is_err(),
        "1.5 is not whole: the rounding is not established"
    );
    // Rounded down under its own switch (seen in AV1, not judged): 1.5
    // gives 1, held to the lower bound 2.
    a.relative_floor = true;
    assert_eq!(a.level(&s, max, &rel, &mut used), Ok(2));
    assert!(used.contains(rules::AV_LEVEL_RELATIVE_FLOOR));
    a.player_level = Some(5);
    assert_eq!(a.level(&s, max, &rel, &mut used), Ok(7), "7.5 down to 7");
    a.relative_floor = false;
    a.player_level = Some(2);
    assert_eq!(a.level(&s, max, &rel, &mut used), Ok(3));
    assert_eq!(a.level(&s, max, &Holder::Player, &mut used), Ok(2));
    a.player_level = None;
    assert!(a.level(&s, max, &Holder::Player, &mut used).is_err());
    assert!(a
        .level(&s, max, &Holder::Ref(key(A_TPL)), &mut used)
        .is_err());
}

/// Confirmation batch 1 (osp-f4se-measure `docs/cf1.md`, rule
/// `av_level_relative_zero_av1_v1`, with the pending
/// `av_level_relative_floor_v1` under its switch): the levels the
/// pre-registration fixes before the run for a base with the relative flag,
/// word 750 and bounds 0 and 0 (the only relative word below 1000 among
/// the untemplated bases of the first master), at player levels 1, 13, 17
/// and 26. Only level 1 rests on the lower bound 0 staying 0.
#[test]
fn confirm_batch_1_relative_750_levels_fixed_before_the_run() {
    let s = store();
    let max = 1 << 24;
    let mut used = Used::new();
    let mut a = avs(&s, &mut used);
    a.relative_floor = true;
    let rel = Holder::Ref(key(A_REL750));
    for (player, want) in [(1, 0), (13, 9), (17, 12), (26, 19)] {
        a.player_level = Some(player);
        let mut used = Used::new();
        assert_eq!(
            a.level(&s, max, &rel, &mut used),
            Ok(want),
            "player level {player}"
        );
        assert_eq!(
            used.contains(rules::AV_LEVEL_RELATIVE_ZERO),
            want < 1,
            "player level {player}"
        );
        assert!(used.contains(rules::AV_LEVEL_RELATIVE_FLOOR));
    }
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
fn functions_14_and_80_answer_from_the_store_when_it_is_on() {
    let s = store();
    let cx = Context {
        order: s.order(),
        plugin: 0,
    };
    let mut used = Used::new();
    let a = avs(&s, &mut used);
    // Off: function 14 is not evaluated, as before.
    let mut off = StaticFacts::new_game(&s, 1 << 24);
    let (t, _) = eval_one(&ctda(14, 5.0, RACED, 2, A_REL), cx, "t", &mut off);
    assert!(matches!(t, Truth::Undetermined(_)));
    let mut f = StaticFacts::new_game(&s, 1 << 24).with_actor_values(a.clone());
    let (t, used) = eval_one(&ctda(14, 5.0, RACED, 2, A_REL), cx, "t", &mut f);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_14));
    assert!(used.contains(rules::AV_BASE_RECORDS));
    let (t, _) = eval_one(&ctda(14, 6.0, RACED, 2, A_REL), cx, "t", &mut f);
    assert_eq!(t, Truth::False);
    // An actor's attribute is not answered without its switch.
    let (t, _) = eval_one(&ctda(14, 4.0, STR, 2, A_REL), cx, "t", &mut f);
    assert!(matches!(t, Truth::Undetermined(_)));
    // The player by the reference word 0x14 of the first plugin, with the
    // player word on: health 85 at level 1.
    let (t, _) = eval_one(&ctda(14, 85.0, HP, 2, 0x14), cx, "t", &mut f);
    assert!(matches!(t, Truth::Undetermined(_)), "player word off");
    let mut pw = StaticFacts::new_game(&s, 1 << 24)
        .with_actor_values(a.clone())
        .with_player_word();
    let (t, used) = eval_one(&ctda(14, 85.0, HP, 2, 0x14), cx, "t", &mut pw);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::AV_PLAYER_HEALTH_E1));
    let (t, used) = eval_one(&ctda(80, 1.0, 0, 2, 0x14), cx, "t", &mut pw);
    assert_eq!(t, Truth::True);
    assert!(used.contains(rules::COND_FN_80));
    // A subject the interpreter does not know stays open.
    let (t, _) = eval_one(&ctda(14, 4.0, STR, 0, 0), cx, "t", &mut f);
    assert!(matches!(t, Truth::Undetermined(_)));
}

fn call(name: &str, receiver: usize, args: Vec<Val>) -> NativeCall {
    let script = if name == "getlevel" {
        "actor"
    } else {
        "objectreference"
    };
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
fn the_natives_read_and_change_the_store_and_the_assumption_comes_first() {
    let s = store();
    let b = Budget::new(1 << 24);
    let max = 1 << 24;
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, max);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let actor = crate::data::record_object(w, &s, &key(A_REL), "actor", &b).unwrap();
    let other =
        Val::Object(crate::data::record_object(w, &s, &key(OTHER), "actorvalue", &b).unwrap());
    let hp = Val::Object(crate::data::record_object(w, &s, &key(HP), "actorvalue", &b).unwrap());
    let player = w.player("actor");
    let get = |o: usize, av: &Val| call("getvalue", o, vec![av.clone()]);
    let value = |r: Option<Reply>| match r {
        Some(Reply::Value(Val::Float(x))) => Some(x),
        Some(Reply::Value(Val::Int(n))) => Some(n as f32),
        _ => None,
    };
    // Off: left to the other hosts.
    assert!(runstate::native(&s, max, &get(actor, &other), w).is_none());
    let mut used = Used::new();
    w.runstate.avs = avs(&s, &mut used);
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(100.0)
    );
    assert_eq!(
        value(runstate::native(&s, max, &get(player, &hp), w)),
        Some(85.0)
    );
    let set = call("setvalue", actor, vec![other.clone(), Val::Float(40.0)]);
    assert!(matches!(
        runstate::native(&s, max, &set, w),
        Some(Reply::Value(Val::None))
    ));
    let dmg = call("damagevalue", actor, vec![other.clone(), Val::Float(15.0)]);
    assert!(runstate::native(&s, max, &dmg, w).is_some());
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(25.0)
    );
    let base = call("getbasevalue", actor, vec![other.clone()]);
    assert_eq!(value(runstate::native(&s, max, &base, w)), Some(40.0));
    let res = call("restorevalue", actor, vec![other.clone(), Val::Int(15)]);
    assert!(runstate::native(&s, max, &res, w).is_some());
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(40.0)
    );
    // ModValue moves the modifier (AV1): the value rises by 1, the base
    // does not.
    let m = call("modvalue", actor, vec![other.clone(), Val::Float(1.0)]);
    assert!(runstate::native(&s, max, &m, w).is_some());
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(41.0)
    );
    assert_eq!(value(runstate::native(&s, max, &base, w)), Some(40.0));
    let m = call("modvalue", actor, vec![other.clone(), Val::Float(-1.0)]);
    assert!(runstate::native(&s, max, &m, w).is_some());
    // An undetermined amount opens it; a set closes it.
    let open = call("setvalue", actor, vec![other.clone(), Val::None]);
    assert!(runstate::native(&s, max, &open, w).is_none());
    assert!(runstate::native(&s, max, &set, w).is_some());
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(40.0)
    );
    // The levels.
    w.runstate.avs.player_level = Some(4);
    assert_eq!(
        value(runstate::native(
            &s,
            max,
            &call("getlevel", actor, vec![]),
            w
        )),
        Some(6.0)
    );
    assert_eq!(
        value(runstate::native(
            &s,
            max,
            &call("getlevel", player, vec![]),
            w
        )),
        Some(4.0)
    );
    // The caller's assumption answers GetValue before the store.
    w.runstate.actor_values.insert((rk(A_REL), rk(OTHER)), 9.0);
    assert_eq!(
        value(runstate::native(&s, max, &get(actor, &other), w)),
        Some(9.0)
    );
    assert!(w
        .runstate
        .counts
        .contains_key("actor values\tanswered from the caller's assumption"));
    assert!(w
        .runstate
        .counts
        .contains_key("actor values\tanswered from the store"));
    assert!(w
        .runstate
        .counts
        .contains_key("actor values\tGetLevel answered from the store"));
}

#[test]
fn the_measured_rules_are_supported_and_listed_apart_from_the_pending() {
    for r in rules::MEASURED {
        assert!(!rules::ALL.contains(&r), "{r}");
    }
    let tsv = rules::REGISTRY;
    for r in rules::MEASURED {
        let row = tsv
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r} has no row"));
        let cols: Vec<&str> = row.split('\t').collect();
        assert!(matches!(cols[5], "supported" | "observed"), "{r}");
        let file = if rules::MEASURED_AL1.contains(&r) {
            "al1-windows-2026-12-05.json"
        } else if rules::MEASURED_E2.contains(&r) {
            "e2-windows-2026-12-05.json"
        } else if rules::MEASURED_AV1.contains(&r) {
            "av1-windows-2026-12-05.json"
        } else if rules::MEASURED_IT1.contains(&r) {
            "it1-windows-2026-12-05.json"
        } else if rules::MEASURED_C1.contains(&r) {
            "c1-windows-2026-12-05.json"
        } else if rules::MEASURED_DM1.contains(&r) {
            "dm1-windows-2026-12-06.json"
        } else if rules::MEASURED_AM1.contains(&r) {
            "am1-windows-2026-12-06.json"
        } else if rules::MEASURED_EF1.contains(&r) {
            "ef1-windows-2026-12-06.json"
        } else if rules::MEASURED_PK1.contains(&r) {
            "pk1-windows-2026-12-06.json"
        } else if rules::MEASURED_CF1.contains(&r) {
            "cf1-windows-2026-12-12.json"
        } else if rules::MEASURED_CF7.contains(&r) {
            "cf7-windows-2026-12-13.json"
        } else if rules::MEASURED_CF8.contains(&r) {
            "cf8-windows-2026-12-13.json"
        } else if rules::MEASURED_CF9.contains(&r) {
            "cf9-windows-2026-12-13.json"
        } else {
            "e1-windows-2026-12-05.json"
        };
        assert!(cols[6].contains(file), "{r}");
    }
    for r in rules::MEASURED_AV1 {
        assert!(rules::MEASURED.contains(&r), "{r}");
        let row = tsv
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap_or_else(|| panic!("{r} has no row"));
        assert!(row.contains("av1-windows-2026-12-05.json"), "{r}");
    }
    for r in [
        rules::AV_DERIVED_OUTSIDE_E1,
        rules::AV_LEVEL_RELATIVE,
        rules::AV_NPC_ATTRIBUTES_PLUS_FOUR,
        rules::AV_BASE_RECORDS,
        rules::AV_BASE_AVIF_DEFAULT,
    ] {
        assert!(rules::ALL.contains(&r), "{r}");
    }
    // The rule AV1 refuted stays in the registry as refuted.
    let old = tsv
        .lines()
        .find(|l| l.split('\t').next() == Some("av_value_base_minus_damage_v1"))
        .expect("the refuted rule's row");
    assert_eq!(old.split('\t').nth(5), Some("refuted"));
}

#[test]
fn the_xp_curve_and_rewards_follow_av1_and_raise_the_level() {
    // AV1's totals: level 2 at 200, 3 at 475, 11 at 5,475 (5,476 gave 11).
    assert_eq!(avstore::xp_total(1), 0.0);
    assert_eq!(avstore::xp_total(2), 200.0);
    assert_eq!(avstore::xp_total(3), 475.0);
    assert_eq!(avstore::xp_total(11), 5375.0);
    assert_eq!(avstore::level_for_xp(199.0), Ok(1));
    assert_eq!(avstore::level_for_xp(200.0), Ok(2));
    assert_eq!(avstore::level_for_xp(474.0), Ok(2));
    assert_eq!(avstore::level_for_xp(475.0), Ok(3));
    assert_eq!(avstore::level_for_xp(5476.0), Ok(11));
    assert_eq!(avstore::level_for_xp(avstore::xp_total(101)), Ok(101));
    assert!(avstore::level_for_xp(avstore::xp_total(102)).is_err());
    // Rewards: direct N; else N(1 + 0.03 I), unrounded (17 at I 1: 17.51).
    assert_eq!(avstore::reward_xp(100.0, true, 1.0), 100.0);
    assert!((avstore::reward_xp(17.0, false, 1.0) - 17.51).abs() < 1e-9);
    assert!((avstore::reward_xp(2.0, false, 10.0) - 2.6).abs() < 1e-9);
    let s = store();
    let max = 1 << 24;
    let mut used = Used::new();
    let mut a = avs(&s, &mut used);
    // No Intelligence named: a reward that is not direct leaves the XP and
    // the level open; a direct one does not need it.
    a.xp = Some(0.0);
    let mut used = Used::new();
    assert_eq!(a.reward(&s, max, 150.0, true, &mut used), Ok(150.0));
    assert_eq!((a.xp, a.player_level), (Some(150.0), Some(1)));
    assert!(used.contains(rules::AV_REWARD_XP));
    assert!(used.contains(rules::AV_XP_LEVEL_CURVE));
    assert_eq!(a.reward(&s, max, 50.0, true, &mut used), Ok(50.0));
    assert_eq!((a.xp, a.player_level), (Some(200.0), Some(2)));
    // Intelligence named (RACED stands in: the player's base lists none of
    // it, the race 3): 100 not direct gives 109.
    a.roles.insert(Role::Intelligence, rk(RACED));
    let got = a.reward(&s, max, 100.0, false, &mut used).unwrap();
    assert!((got - 109.0).abs() < 1e-9, "{got}");
    assert!((a.xp.unwrap() - 309.0).abs() < 1e-9);
    assert_eq!(a.player_level, Some(2));
    // The XP actor value, named, reads the running total.
    a.roles.insert(Role::Experience, rk(BARE));
    let xp = a
        .value(&s, max, &Holder::Player, &rk(BARE), &mut used)
        .unwrap();
    assert!((xp - 309.0).abs() < 1e-6, "{xp}");
    // An unknown XP leaves the level open after a reward.
    a.xp = None;
    assert!(a.reward(&s, max, 10.0, true, &mut used).is_err());
    assert_eq!(a.player_level, None);
}

#[test]
fn reward_player_xp_is_held_by_the_store_and_raises_get_level() {
    let s = store();
    let max = 1 << 24;
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, max);
    let mut vm = Vm::new(&mut l, &mut host);
    let w = &mut vm.world;
    let mut used = Used::new();
    w.runstate.avs = avs(&s, &mut used);
    w.runstate.avs.xp = Some(0.0);
    let player = w.player("actor");
    let reward = |n: i32, direct: bool| NativeCall {
        script: "game".into(),
        name: "rewardplayerxp".into(),
        receiver: None,
        instance: None,
        args: vec![Val::Int(n), Val::Bool(direct)],
        param_types: Vec::new(),
        return_type: "none".into(),
    };
    assert!(matches!(
        runstate::native(&s, max, &reward(475, true), w),
        Some(Reply::Value(Val::None))
    ));
    assert!(matches!(
        runstate::native(&s, max, &call("getlevel", player, vec![]), w),
        Some(Reply::Value(Val::Int(3)))
    ));
    assert!(w
        .runstate
        .counts
        .contains_key("actor values\tRewardPlayerXP held by the store"));
    // Not direct without Intelligence named: open, and so is the level.
    assert!(runstate::native(&s, max, &reward(10, false), w).is_none());
    assert!(runstate::native(&s, max, &call("getlevel", player, vec![]), w).is_none());
}
