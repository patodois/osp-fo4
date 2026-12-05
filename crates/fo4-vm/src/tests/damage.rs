//! The damage step over synthetic plugins and scripts (no game data): the
//! record readers of `fo4_plugin::damage`, E2's published numbers, the
//! model's hits, deaths, `IsDead`, condition 46 and `Kill`, and two
//! headless fights whose hits print the loss and the rules each relied on.
use super::assemble;
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder, Role, Used},
    cond::{Facts, Party, StaticFacts},
    damage::{self, Formula, Kind, Switches, TypeRule},
    invstore::Inventories,
    quest::QuestHost,
    rules, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{damage as rec, typed::Store};

const MAX: u64 = 1 << 24;
const HP: u32 = 0x900;
const AP: u32 = 0x901;
const CW: u32 = 0x902;
const STR: u32 = 0x903;
const END: u32 = 0x904;
const AGI: u32 = 0x905;
/// The damage resistance the caller names (NAM0 0).
const DR: u32 = 0x906;
/// The energy resistance the caller names (NAM0 0).
const ER: u32 = 0x907;
/// A limb condition (NAM0 100).
const LIMB: u32 = 0x908;
/// A damage type (energy).
const EN: u32 = 0x910;
const RACE: u32 = 0x911;
/// The player's base: level 1, each attribute 1 (health 85 by E1).
const PB: u32 = 0x920;
const NPC: u32 = 0x921;
/// An armour of rating 20 and 15 energy resistance.
const ARM: u32 = 0x930;
/// The same with an object template.
const ARMT: u32 = 0x931;
/// A weapon storing 8.
const WPN: u32 = 0x940;
/// A weapon with typed damage only.
const WPNE: u32 = 0x941;
const CELL: u32 = 0x950;
/// A placed actor.
const A1: u32 = 0x960;
/// A placed actor whose record carries header flag 0x200.
const A2: u32 = 0x961;

fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
fn avif(id: u32, nam0: f32) -> Vec<u8> {
    record(
        b"AVIF",
        id,
        &[
            sub(b"EDID", b"AV\0"),
            sub(b"NAM0", &nam0.to_le_bytes()),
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
fn dama(pairs: &[(u32, u32)]) -> Vec<u8> {
    let mut d = Vec::new();
    for (k, v) in pairs {
        d.extend(k.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    sub(b"DAMA", &d)
}
fn weapon_dnam(ammo: u32, base: u16) -> Vec<u8> {
    let mut d = vec![0u8; rec::WEAPON_DNAM_SIZE];
    d[0..4].copy_from_slice(&ammo.to_le_bytes());
    d[rec::WEAPON_BASE_DAMAGE_AT..rec::WEAPON_BASE_DAMAGE_AT + 2]
        .copy_from_slice(&base.to_le_bytes());
    sub(b"DNAM", &d)
}
fn armour(id: u32, templated: bool) -> Vec<u8> {
    let mut fnam = 20u16.to_le_bytes().to_vec();
    fnam.extend([0u8; 6]);
    let mut data = 10i32.to_le_bytes().to_vec();
    data.extend(3.0f32.to_le_bytes());
    data.extend([0u8; 4]);
    let mut d = vec![
        sub(b"EDID", b"A\0"),
        sub(b"BOD2", &w(1)),
        sub(b"DATA", &data),
        sub(b"FNAM", &fnam),
        dama(&[(EN, 15)]),
    ];
    if templated {
        d.push(sub(b"OBTE", &w(0)));
    }
    record(b"ARMO", id, &d.concat())
}

fn store() -> Store {
    let avifs = [
        avif(HP, 0.0),
        avif(AP, 0.0),
        avif(CW, 0.0),
        avif(STR, 0.0),
        avif(END, 0.0),
        avif(AGI, 0.0),
        avif(DR, 0.0),
        avif(ER, 0.0),
        avif(LIMB, 100.0),
    ]
    .concat();
    let mut dnam = 7u32.to_le_bytes().to_vec();
    dnam.extend(0u32.to_le_bytes());
    let dmgt = record(
        b"DMGT",
        EN,
        &[sub(b"EDID", b"E\0"), sub(b"DNAM", &dnam)].concat(),
    );
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let npcs = [
        record(
            b"NPC_",
            PB,
            &[
                sub(b"EDID", b"P\0"),
                acbs(1),
                sub(b"RNAM", &w(RACE)),
                prps(&[(STR, 1.0), (END, 1.0), (AGI, 1.0)]),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NPC,
            &[sub(b"EDID", b"N\0"), acbs(1), sub(b"RNAM", &w(RACE))].concat(),
        ),
    ]
    .concat();
    let armo = [armour(ARM, false), armour(ARMT, true)].concat();
    let crdt = {
        let mut c = 2.0f32.to_le_bytes().to_vec();
        c.extend(1.0f32.to_le_bytes());
        c.extend(0u32.to_le_bytes());
        c
    };
    let weap = [
        record(
            b"WEAP",
            WPN,
            &[sub(b"EDID", b"W\0"), weapon_dnam(0, 8), sub(b"CRDT", &crdt)].concat(),
        ),
        record(
            b"WEAP",
            WPNE,
            &[sub(b"EDID", b"X\0"), weapon_dnam(0, 0), dama(&[(EN, 30)])].concat(),
        ),
    ]
    .concat();
    let mut flagged = record(b"ACHR", A2, &sub(b"NAME", &w(NPC)));
    flagged[8..12].copy_from_slice(&0x200u32.to_le_bytes());
    let refs = [record(b"ACHR", A1, &sub(b"NAME", &w(NPC))), flagged].concat();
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
    for (sig, data) in [
        (*b"AVIF", avifs),
        (*b"DMGT", dmgt),
        (*b"RACE", race),
        (*b"NPC_", npcs),
        (*b"ARMO", armo),
        (*b"WEAP", weap),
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
    ] {
        a.roles.insert(r, rk(id));
    }
    a.player_base = Some(key(PB));
    a.player_level = Some(a.start_level(s, MAX, &mut Used::new()).unwrap());
    a
}

fn items() -> Inventories {
    let mut i = Inventories::default();
    i.on = true;
    i.player_base = Some(key(PB));
    i.max = MAX;
    i
}

fn switches() -> Switches {
    Switches {
        model: true,
        resist: Some(key(DR)),
        ..Switches::default()
    }
}

/// A watcher on an actor: counts hits, dying and deaths, registers for its
/// own hits in OnInit (never delivered by a run) and again in OnHit.
fn lib() -> crate::MapLibrary {
    let mut l = super::quest::library();
    l.add(assemble(
        "script ScriptObject
         func OnInit none
         func RegisterForHitEvent none native ScriptObject akTarget Form akAggressorFilter Form akSourceFilter Form akProjectileFilter Int aiPowerFilter Int aiSneakFilter Int aiBashFilter Int aiBlockFilter Bool abMatch",
    ));
    l.add(assemble(
        "script Actor extends ObjectReference
         func IsDead Bool native
         func Kill none native Actor akKiller",
    ));
    l.add(assemble(
        "script Watcher extends Actor
         var Int hits 0
         var Int dying 0
         var Int deaths 0
         func OnInit none
         local ScriptObject ::me
         local none ::n
         14 ::me self
         23 RegisterForHitEvent self ::n 9 ::me none none none -1 -1 -1 -1 true
         func OnHit none ObjectReference akTarget ObjectReference akAggressor Form akSource Projectile akProjectile Bool abPower Bool abSneak Bool abBash Bool abBlocked String asMaterial
         local ScriptObject ::me
         local none ::n
         1 hits hits 1
         14 ::me self
         23 RegisterForHitEvent self ::n 9 ::me none none none -1 -1 -1 -1 true
         func OnDying none Actor akKiller
         1 dying dying 1
         func OnDeath none Actor akKiller
         1 deaths deaths 1",
    ));
    l
}

fn var(vm: &Vm<'_>, i: crate::InstId, n: &str) -> Val {
    vm.world.instances[i]
        .vars
        .iter()
        .find(|v| v.name.eq_ignore_ascii_case(n))
        .map(|v| v.value.clone())
        .unwrap_or(Val::None)
}

fn call(name: &str, receiver: usize, args: Vec<Val>) -> NativeCall {
    NativeCall {
        script: "actor".into(),
        name: name.into(),
        receiver: Some(Val::Object(receiver)),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: "bool".into(),
    }
}

#[test]
fn the_readers_take_the_damage_fields_as_stored() {
    let s = store();
    let b = Budget::new(MAX);
    let (r, p) = s.raw_with_plugin(&key(WPN), &b).unwrap().unwrap();
    let wpn = rec::Weapon::decode(&r, s.order(), p, &b).unwrap();
    assert_eq!(
        (wpn.ammo.clone(), wpn.base_damage, wpn.typed.len()),
        (None, 8, 0)
    );
    assert_eq!(wpn.critical, Some((2.0, 1.0, None)));
    assert!(!wpn.templated);
    let (r, p) = s.raw_with_plugin(&key(WPNE), &b).unwrap().unwrap();
    let e = rec::Weapon::decode(&r, s.order(), p, &b).unwrap();
    assert_eq!(e.base_damage, 0);
    assert_eq!(e.typed[0].damage_type, Some(key(EN)));
    assert_eq!(e.typed[0].amount, 30);
    let (r, p) = s.raw_with_plugin(&key(ARM), &b).unwrap().unwrap();
    let a = rec::Armour::decode(&r, s.order(), p, &b).unwrap();
    assert_eq!((a.rating, a.templated), (20, false));
    assert_eq!(a.typed[0].amount, 15);
    let (r, p) = s.raw_with_plugin(&key(ARMT), &b).unwrap().unwrap();
    assert!(rec::Armour::decode(&r, s.order(), p, &b).unwrap().templated);
    let (r, p) = s.raw_with_plugin(&key(EN), &b).unwrap().unwrap();
    let t = rec::DamageType::decode(&r, s.order(), p).unwrap();
    assert_eq!((t.word0, t.spell), (7, None));
    // The wrong record type is refused.
    assert!(rec::Armour::decode(&r, s.order(), p, &b).is_err());
    assert!(rec::Weapon::decode(&r, s.order(), p, &b).is_err());
}

#[test]
fn e2s_published_numbers_are_reproduced_to_their_residuals() {
    // results/e2-windows-2026-12-05.json: (R, smallest repeated loss,
    // predicted from zero resistance, residual).
    let rows = [
        (
            10.0,
            2.837_600_708_007_812_5,
            2.837_596_509_456_191,
            4.198_551_621_481_528e-6,
        ),
        (
            50.0,
            1.576_980_590_820_312_5,
            1.576_981_443_556_687_3,
            -8.527_363_748_456_196e-7,
        ),
        (
            100.0,
            1.224_479_675_292_968_8,
            1.224_476_999_281_734_8,
            2.676_011_233_937_458_7e-6,
        ),
    ];
    for (r, observed, predicted, residual) in rows {
        let ours = damage::e2_loss(damage::E2_D, r).unwrap();
        assert!((ours - predicted).abs() < 1e-12, "{r}: {ours}");
        assert!(((observed - ours) - residual).abs() < 1e-12, "{r}");
        println!(
            "E2 R {r}: ours {ours:.9}, observed {observed:.9}, residual {:.3e}",
            observed - ours
        );
    }
    // At resistance 0 the loss is D.
    assert_eq!(damage::e2_loss(damage::E2_D, 0.0), Some(damage::E2_D));
    // The fitted exponent is the setting's.
    assert!((-0.364_999_978_100_806 + damage::E2_EXPONENT).abs() < 1e-7);
    // E2's conditions.
    assert!(damage::within_e2(false, true, damage::E2_D, 10.0).is_ok());
    assert!(damage::within_e2(false, true, damage::E2_D, 0.0).is_ok());
    assert!(damage::within_e2(false, true, damage::E2_D, 5.0).is_err());
    assert!(damage::within_e2(false, true, damage::E2_D, 101.0).is_err());
    assert!(damage::within_e2(false, true, 8.0, 50.0).is_err());
    assert!(damage::within_e2(true, false, damage::E2_D, 50.0).is_err());
    assert!(damage::within_e2(false, false, damage::E2_D, 50.0).is_err());
    // The bounds hold only far from E2's range; a negative resistance is
    // refused.
    assert!(!Formula::E2.loss(damage::E2_D, 10.0).unwrap().1);
    let (l, bound) = Formula::E2.loss(damage::E2_D, 0.5).unwrap();
    assert!(bound && (l - damage::E2_D * damage::E2_MAX).abs() < 1e-12);
    assert!(Formula::E2.loss(damage::E2_D, -1.0).is_err());
}

#[test]
fn the_headless_fight_an_actor_kills_the_player_by_e2_hit_by_hit() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a = crate::data::record_object(&mut vm.world, &s, &key(A1), "actor", &b).unwrap();
    let p = vm.world.player("actor");
    vm.world.runstate.avs = avs(&s);
    vm.world.runstate.items = items();
    vm.world.damage.sw = Switches {
        death_at_zero: true,
        alive_at_start: true,
        ..switches()
    };
    // The player's damage resistance at 10, as E2 set it.
    vm.world
        .runstate
        .avs
        .set_base(&Holder::Player, &rk(DR), 10.0);
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, p),
        Ok((false, rules::DAMAGE_ALIVE_AT_START))
    );
    println!("fight 1: an actor hits the player, D 6.6, the player's resistance 10, health 85");
    let mut n = 0;
    loop {
        n += 1;
        let r = damage::attack(&mut vm, &s, a, p, &Kind::Physical(damage::E2_D), true, &b).unwrap();
        println!("  hit {n}: {}", r.what);
        assert!(r.what.contains(rules::DAMAGE_PHYSICAL_E2), "{}", r.what);
        assert!(r.what.contains("loss 2.83759"), "{}", r.what);
        if r.what.ends_with("dies") {
            break;
        }
        assert!(n < 40);
    }
    // 85 / 2.8376 = 29.96: the 30th hit takes the health below 0.
    assert_eq!(n, 30);
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, p),
        Ok((true, rules::DAMAGE_DEATH_AT_ZERO))
    );
    // IsDead from the model; a hit on the dead loses nothing.
    let isdead = call("isdead", p, Vec::new());
    assert!(matches!(
        damage::native(&s, MAX, &isdead, &mut vm.world),
        Some(Reply::Value(Val::Bool(true)))
    ));
    let r = damage::attack(&mut vm, &s, a, p, &Kind::Physical(damage::E2_D), true, &b).unwrap();
    assert!(r.what.contains("no loss"));
    for rule in [
        rules::DAMAGE_PHYSICAL_E2,
        rules::DAMAGE_HIT_HEALTH,
        rules::DAMAGE_DEATH_AT_ZERO,
    ] {
        assert!(vm.rules.contains(rule), "{rule}");
    }
    assert!(!vm.rules.contains(rules::DAMAGE_PHYSICAL_OUTSIDE_E2));
}

#[test]
fn the_headless_fight_the_player_kills_an_actor_only_under_pending_rules() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a = crate::data::record_object(&mut vm.world, &s, &key(A1), "actor", &b).unwrap();
    vm.world.objects[a].attached = true;
    let me = vm.instantiate(Some(a), "watcher").unwrap();
    let p = vm.world.player("actor");
    vm.world.runstate.avs = avs(&s);
    vm.world.runstate.items = items();
    vm.world.fights.hits = true;
    vm.world.fights.init_registrations = true;
    vm.world.fights.death_events = true;
    vm.world.damage.sw = Switches {
        death_at_zero: true,
        events: true,
        ..switches()
    };
    let who = Holder::Ref(key(A1));
    // An actor's health is not measured: the caller sets it.
    vm.world.runstate.avs.set_base(&who, &rk(HP), 20.0);
    println!("fight 2: the player hits an actor, D 8, the actor's resistance its record's (0), health 20 set by the caller");
    // Outside E2 and its switch off: the loss and the health are open,
    // and so is the death.
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(8.0), true, &b).unwrap();
    println!("  without --damage-outside-e2: {}", r.what);
    assert!(r.what.contains("loss undetermined"), "{}", r.what);
    assert!(damage::is_dead(&s, MAX, &vm.world, a).is_err());
    // A new health from the caller; the pending rule on.
    vm.world.runstate.avs.set_base(&who, &rk(HP), 20.0);
    vm.world.runstate.avs.restore(&who, &rk(HP), 1000.0);
    vm.world.damage.open.clear();
    vm.world.damage.sw.outside_e2 = true;
    let mut n = 0;
    loop {
        n += 1;
        let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(8.0), true, &b).unwrap();
        println!("  hit {n}: {}", r.what);
        assert!(r.what.contains(rules::DAMAGE_PHYSICAL_OUTSIDE_E2));
        assert!(r.what.contains("loss 8.000000"), "{}", r.what);
        if r.what.ends_with("dies") {
            break;
        }
        assert!(n < 10);
    }
    assert_eq!(n, 3);
    // The model's events: every hit raises OnHit, the open one too (the
    // init reading registers on the first, OnHit again on the next), then
    // dying and death.
    assert_eq!(var(&vm, me, "hits"), Val::Int(4));
    assert_eq!(var(&vm, me, "dying"), Val::Int(1));
    assert_eq!(var(&vm, me, "deaths"), Val::Int(1));
    assert!(vm.world.fights.dead.contains(&a));
    assert!(vm.rules.contains(rules::DAMAGE_MODEL_EVENTS));
}

#[test]
fn armour_typed_damage_weapon_records_and_limbs_each_stay_open_unless_named() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a = crate::data::record_object(&mut vm.world, &s, &key(A1), "actor", &b).unwrap();
    let p = vm.world.player("actor");
    vm.world.runstate.avs = avs(&s);
    vm.world.runstate.items = items();
    vm.world.damage.sw = Switches {
        outside_e2: true,
        limbs: vec![key(LIMB)],
        ..switches()
    };
    let who = Holder::Ref(key(A1));
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    // A worn armour: open without its rule.
    {
        let rs = &mut vm.world.runstate;
        rs.items.equip(
            &s,
            MAX,
            &who,
            &key(ARM),
            Some(&mut rs.avs),
            &mut Used::new(),
        );
    }
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(8.0), true, &b).unwrap();
    assert!(r.what.contains("wears armour"), "{}", r.what);
    // With it: 0 + 20; 8(0.15*8/20)^0.365.
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    vm.world.damage.sw.armour = true;
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Physical(8.0), true, &b).unwrap();
    println!("  armour: {}", r.what);
    let want = 8.0 * (damage::E2_FACTOR * 8.0 / 20.0).powf(damage::E2_EXPONENT);
    assert!(r.what.contains(&format!("loss {want:.6}")), "{}", r.what);
    assert!(r.what.contains(rules::DAMAGE_ARMOUR_SUM));
    // The limb condition is left open by the hit.
    let mut used = Used::new();
    assert!(vm
        .world
        .runstate
        .avs
        .value(&s, MAX, &who, &rk(LIMB), &mut used)
        .is_err());
    // A damage type the caller does not name: open; named, its formula
    // over the type's resistance plus the armour's amount of it (15).
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Typed(key(EN), 10.0), true, &b).unwrap();
    assert!(r.what.contains("does not name"), "{}", r.what);
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    vm.world.damage.sw.types.push(TypeRule {
        damage_type: key(EN),
        resist: key(ER),
        formula: Formula::E2,
    });
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Typed(key(EN), 10.0), true, &b).unwrap();
    println!("  typed: {}", r.what);
    assert!(r.what.contains("resistance 15"), "{}", r.what);
    assert!(r.what.contains(rules::DAMAGE_TYPED_FORMULA));
    // A weapon record: D is not established.
    let r = damage::attack(&mut vm, &s, p, a, &Kind::Weapon(key(WPN)), true, &b).unwrap();
    println!("  weapon record: {}", r.what);
    assert!(r.what.contains("not established"), "{}", r.what);
    // A templated armour leaves the resistance open.
    let p_who = Holder::Player;
    {
        let rs = &mut vm.world.runstate;
        rs.items.equip(
            &s,
            MAX,
            &p_who,
            &key(ARMT),
            Some(&mut rs.avs),
            &mut Used::new(),
        );
    }
    let r = damage::attack(&mut vm, &s, a, p, &Kind::Physical(damage::E2_D), true, &b).unwrap();
    assert!(r.what.contains("object template"), "{}", r.what);
}

#[test]
fn is_dead_condition_46_and_kill_from_the_model_each_under_its_switch() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a1 = crate::data::record_object(&mut vm.world, &s, &key(A1), "actor", &b).unwrap();
    let a2 = crate::data::record_object(&mut vm.world, &s, &key(A2), "actor", &b).unwrap();
    let p = vm.world.player("actor");
    let isdead = |o| call("isdead", o, Vec::new());
    // Off: nothing answered.
    assert!(damage::native(&s, MAX, &isdead(a1), &mut vm.world).is_none());
    vm.world.damage.sw = switches();
    // On, without the living state at the start: open.
    assert!(damage::native(&s, MAX, &isdead(a1), &mut vm.world).is_none());
    vm.world.damage.sw.alive_at_start = true;
    assert!(matches!(
        damage::native(&s, MAX, &isdead(a1), &mut vm.world),
        Some(Reply::Value(Val::Bool(false)))
    ));
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, a2),
        Err(damage::FLAG_OPEN)
    );
    // Kill only with its switch.
    let kill = call("kill", a1, vec![Val::Object(p)]);
    assert!(damage::native(&s, MAX, &kill, &mut vm.world).is_none());
    vm.world.damage.sw.kill_native = true;
    assert!(damage::native(&s, MAX, &kill, &mut vm.world).is_some());
    assert!(matches!(
        damage::native(&s, MAX, &isdead(a1), &mut vm.world),
        Some(Reply::Value(Val::Bool(true)))
    ));
    assert!(vm.world.damage.used.contains(&rules::DAMAGE_KILL_NATIVE));
    // Condition 46 in the new-game facts: only with the reading.
    let mut off = StaticFacts::new_game(&s, MAX);
    assert!(off.state_dead(&Party::Record(key(A1))).is_err());
    let mut f = StaticFacts::new_game(&s, MAX).with_alive_at_start();
    assert_eq!(f.state_dead(&Party::Player), Ok(false));
    assert_eq!(f.state_dead(&Party::Record(key(A1))), Ok(false));
    assert_eq!(
        f.state_dead(&Party::Record(key(A2))),
        Err(damage::FLAG_OPEN)
    );
}

#[test]
fn the_switches_parse_count_their_words_and_need_the_model() {
    let words = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let mut a = words(&["--damage-armour"]);
    assert!(Switches::take(&mut a).is_err());
    let mut a = words(&["--damage-model"]);
    assert!(Switches::take(&mut a).is_err(), "needs the resistance");
    let mut a = words(&[
        "x",
        "--damage-model",
        "--damage-resist-av",
        "test.esm:000906",
        "--damage-type",
        "test.esm:000910",
        "test.esm:000907",
        "0.25",
        "0.365",
        "0.05",
        "0.99",
        "--damage-limb-condition",
        "test.esm:000908",
        "--damage-death-at-zero",
        "--damage-events",
    ]);
    let n = a.len();
    let sw = Switches::take(&mut a).unwrap();
    assert_eq!(a, vec!["x".to_string()]);
    assert_eq!(sw.words(), n - 1);
    assert_eq!(sw.types[0].formula.factor, 0.25);
    assert_eq!(sw.census_lines().len(), 5);
    assert_eq!(Switches::default().census_lines().len(), 0);
}

#[test]
fn every_rule_of_the_damage_step_is_registered() {
    for r in [
        rules::DAMAGE_HIT_HEALTH,
        rules::DAMAGE_PHYSICAL_OUTSIDE_E2,
        rules::DAMAGE_REDUCTION_BOUNDS,
        rules::DAMAGE_TYPED_FORMULA,
        rules::DAMAGE_ARMOUR_SUM,
        rules::DAMAGE_DEATH_AT_ZERO,
        rules::DAMAGE_KILL_NATIVE,
        rules::DAMAGE_ALIVE_AT_START,
        rules::DAMAGE_MODEL_EVENTS,
    ] {
        assert_eq!(rules::status(r), Some("pending"), "{r}");
        assert!(rules::ALL.contains(&r), "{r}");
    }
    let r = rules::DAMAGE_PHYSICAL_E2;
    assert_eq!(rules::status(r), Some("supported"));
    assert!(rules::MEASURED.contains(&r) && !rules::ALL.contains(&r));
    let row = rules::REGISTRY
        .lines()
        .find(|l| l.split('\t').next() == Some(r))
        .unwrap();
    for part in [
        "e2-windows-2026-12-05.json",
        "501daac6c4bdb4ab87577ea53b8f989e18a0f8973cd9f26f514de7ac09031c52",
        "4.2e-6",
    ] {
        assert!(row.contains(part), "{part}");
    }
}
