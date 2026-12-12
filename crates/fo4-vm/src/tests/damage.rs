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
/// A placed actor of `NPC2`, and one a quest alias holds.
const A3: u32 = 0x962;
const A4: u32 = 0x963;
/// An actor listing action points 50, carry weight none, agility 5,
/// strength 3.
const NPC2: u32 = 0x922;
/// DM1's melee weapons of base 14 and 23, the player's of base 13, an
/// energy weapon of typed damage 24, and a weapon naming ammunition.
const WPN14: u32 = 0x942;
const WPN23: u32 = 0x943;
const WPN13: u32 = 0x944;
const WPNE24: u32 = 0x945;
const WPNA: u32 = 0x946;
/// Untemplated armours of rating 10 (slot 1) and 2 (slot 2).
const ARM10: u32 = 0x932;
const ARM2: u32 = 0x933;
/// A quest whose alias 0 the run fills with `A4`.
const QS: u32 = 0x970;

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
    armour_rated(id, 20, 1, templated)
}
fn armour_rated(id: u32, rating: u16, slot: u32, templated: bool) -> Vec<u8> {
    let mut fnam = rating.to_le_bytes().to_vec();
    fnam.extend([0u8; 6]);
    let mut data = 10i32.to_le_bytes().to_vec();
    data.extend(3.0f32.to_le_bytes());
    data.extend([0u8; 4]);
    let mut d = vec![
        sub(b"EDID", b"A\0"),
        sub(b"BOD2", &w(slot)),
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
        record(
            b"NPC_",
            NPC2,
            &[
                sub(b"EDID", b"M\0"),
                acbs(4),
                sub(b"RNAM", &w(RACE)),
                prps(&[(AP, 50.0), (AGI, 5.0), (STR, 3.0)]),
            ]
            .concat(),
        ),
    ]
    .concat();
    let armo = [
        armour(ARM, false),
        armour(ARMT, true),
        armour_rated(ARM10, 10, 1, false),
        armour_rated(ARM2, 2, 2, false),
    ]
    .concat();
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
        record(
            b"WEAP",
            WPN14,
            &[sub(b"EDID", b"Y\0"), weapon_dnam(0, 14)].concat(),
        ),
        record(
            b"WEAP",
            WPN23,
            &[sub(b"EDID", b"Z\0"), weapon_dnam(0, 23)].concat(),
        ),
        record(
            b"WEAP",
            WPN13,
            &[sub(b"EDID", b"G\0"), weapon_dnam(0, 13)].concat(),
        ),
        record(
            b"WEAP",
            WPNE24,
            &[sub(b"EDID", b"H\0"), weapon_dnam(0, 0), dama(&[(EN, 24)])].concat(),
        ),
        record(
            b"WEAP",
            WPNA,
            &[sub(b"EDID", b"I\0"), weapon_dnam(DR, 8)].concat(),
        ),
    ]
    .concat();
    let qs = [
        sub(b"EDID", b"Q\0"),
        sub(b"ALST", &w(0)),
        sub(b"ALID", b"A\0"),
        sub(b"FNAM", &w(0)),
        sub(b"ALED", &[]),
    ]
    .concat();
    let mut flagged = record(b"ACHR", A2, &sub(b"NAME", &w(NPC)));
    flagged[8..12].copy_from_slice(&0x200u32.to_le_bytes());
    let refs = [
        record(b"ACHR", A1, &sub(b"NAME", &w(NPC))),
        flagged,
        record(b"ACHR", A3, &sub(b"NAME", &w(NPC2))),
        record(b"ACHR", A4, &sub(b"NAME", &w(NPC))),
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
    for (sig, data) in [
        (*b"AVIF", avifs),
        (*b"DMGT", dmgt),
        (*b"RACE", race),
        (*b"NPC_", npcs),
        (*b"ARMO", armo),
        (*b"WEAP", weap),
        (*b"QUST", record(b"QUST", QS, &qs)),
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
    // Without the pending death by a hit: the 30th hit leaves the player's
    // living state open.
    for _ in 0..30 {
        damage::attack(&mut vm, &s, a, p, &Kind::Physical(damage::E2_D), true, &b).unwrap();
    }
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, p),
        Err(damage::HIT_DEATH_OPEN)
    );
    vm.world.damage.open.clear();
    vm.world.runstate.avs = avs(&s);
    vm.world.damage.sw.death_by_hit = true;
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
        Ok((true, rules::DAMAGE_DEATH_BY_HIT))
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
        rules::DAMAGE_DEATH_BY_HIT,
    ] {
        assert!(vm.rules.contains(rule), "{rule}");
    }
    assert!(!vm.rules.contains(rules::DAMAGE_PHYSICAL_OUTSIDE));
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
        death_by_hit: true,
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
        assert!(r.what.contains(rules::DAMAGE_PHYSICAL_OUTSIDE));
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
    // The actor's death at 0 health by a hit: the pending rule; its events
    // DM1's.
    assert!(vm.rules.contains(rules::DAMAGE_DEATH_BY_HIT));
    assert!(vm.rules.contains(rules::DAMAGE_DEATH_EVENTS_DM1));
}

#[test]
fn armour_typed_damage_weapon_records_and_limbs_each_stay_open_unless_named() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let mut vm = Vm::new(&mut l, &mut host);
    let a = crate::data::record_object(&mut vm.world, &s, &key(A1), "actor", &b).unwrap();
    // The attacker: an actor other than the player (the player's hit at a
    // resistance above 0 is DM1's open factor 2).
    let x = crate::data::record_object(&mut vm.world, &s, &key(A2), "actor", &b).unwrap();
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
    let r = damage::attack(&mut vm, &s, x, a, &Kind::Physical(8.0), true, &b).unwrap();
    assert!(r.what.contains("wears armour"), "{}", r.what);
    // With it: 0 + 20; 8(0.15*8/20)^0.365.
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    vm.world.damage.sw.armour = true;
    let r = damage::attack(&mut vm, &s, x, a, &Kind::Physical(8.0), true, &b).unwrap();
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
    let r = damage::attack(&mut vm, &s, x, a, &Kind::Typed(key(EN), 10.0), true, &b).unwrap();
    assert!(r.what.contains("does not name"), "{}", r.what);
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    vm.world.damage.sw.types.push(TypeRule {
        damage_type: key(EN),
        resist: key(ER),
        formula: Formula::E2,
    });
    let r = damage::attack(&mut vm, &s, x, a, &Kind::Typed(key(EN), 10.0), true, &b).unwrap();
    println!("  typed: {}", r.what);
    assert!(r.what.contains("resistance 15"), "{}", r.what);
    assert!(r.what.contains(rules::DAMAGE_TYPED_FORMULA));
    // A weapon record: D is not established.
    let r = damage::attack(&mut vm, &s, x, a, &Kind::Weapon(key(WPN)), true, &b).unwrap();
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
    // Settled after the job: open until then.
    assert!(damage::native(&s, MAX, &isdead(a1), &mut vm.world).is_none());
    assert!(damage::waiting(&vm.world));
    damage::deliver(&mut vm, &s, &b).unwrap();
    assert!(matches!(
        damage::native(&s, MAX, &isdead(a1), &mut vm.world),
        Some(Reply::Value(Val::Bool(true)))
    ));
    assert!(vm.rules.contains(rules::DAMAGE_KILL_DM1));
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
        rules::DAMAGE_PHYSICAL_OUTSIDE,
        rules::DAMAGE_REDUCTION_BOUNDS,
        rules::DAMAGE_TYPED_FORMULA,
        rules::DAMAGE_ARMOUR_SUM,
        rules::DAMAGE_DEATH_AT_ZERO,
        rules::DAMAGE_ALIVE_AT_START,
        rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO,
        rules::DAMAGE_RADIATION_RADS,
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

// DM1 (results/dm1-windows-2026-12-06.json of the measuring repository at
// 5f2c8f7): the numbers below are the file's.

/// The loss a hit's line prints, or `None` when it is undetermined.
fn loss_of(line: &str) -> Option<f64> {
    let i = line.find(": loss ")? + 7;
    line[i..].split_whitespace().next()?.parse().ok()
}

/// A world with the models on, an actor `A1`, and the switches given.
fn dm1_vm<'v, 's: 'v>(
    s: &'s Store,
    l: &'v mut crate::MapLibrary,
    host: &'v mut QuestHost<'s>,
    sw: Switches,
) -> (Vm<'v>, usize, usize) {
    let b = Budget::new(MAX);
    let mut vm = Vm::new(l, host);
    let a = crate::data::record_object(&mut vm.world, s, &key(A1), "actor", &b).unwrap();
    let p = vm.world.player("actor");
    vm.world.runstate.avs = avs(s);
    vm.world.runstate.items = items();
    vm.world.damage.sw = sw;
    // The settings read from the data: DM1's (the run reads them by the
    // caller's editor IDs, `--damage-settings`).
    vm.world.damage.settings = Some(Ok(Formula::E2));
    (vm, a, p)
}

#[test]
fn dm1_melee_hits_take_0_825_of_the_weapon_record_and_a_power_hit_1_5_times() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let sw = Switches {
        melee_weapon: true,
        formula_dm1: true,
        ..switches()
    };
    let (mut vm, a, p) = dm1_vm(&s, &mut l, &mut host, sw);
    // DM1 part A at R 0: base 8, 14, 23; plain and power.
    for (wpn, plain, power) in [
        (WPN, 6.6, 9.9),
        (WPN14, 11.55, 17.325),
        (WPN23, 18.975, 28.4625),
    ] {
        for (pw, want) in [(false, plain), (true, power)] {
            let r =
                damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(wpn), pw), false, &b).unwrap();
            println!("  DM1 melee: {}", r.what);
            let got = loss_of(&r.what).unwrap_or_else(|| panic!("{}", r.what));
            assert!((got - want).abs() < 1e-6, "{}", r.what);
            assert!(
                r.what.contains(rules::DAMAGE_MELEE_WEAPON_DM1),
                "{}",
                r.what
            );
        }
    }
    // Off: the weapon record's D is not established.
    vm.world.damage.sw.melee_weapon = false;
    let r = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), false), false, &b).unwrap();
    assert!(loss_of(&r.what).is_none(), "{}", r.what);
    vm.world.damage.sw.melee_weapon = true;
    // Outside DM1's cases: a weapon naming ammunition, typed damage, the
    // player's melee hit, a target other than the player.
    for (x, y, wpn) in [(a, p, WPNA), (a, p, WPNE), (p, a, WPN)] {
        let r =
            damage::attack(&mut vm, &s, x, y, &Kind::Melee(key(wpn), false), false, &b).unwrap();
        assert!(loss_of(&r.what).is_none(), "{}", r.what);
    }
}

#[test]
fn dm1_the_formula_with_the_multiplier_bounded_reproduces_part_a() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let sw = Switches {
        melee_weapon: true,
        formula_dm1: true,
        ..switches()
    };
    let (mut vm, a, p) = dm1_vm(&s, &mut l, &mut host, sw);
    // (R, plain, power) as DM1 printed them (4 decimals).
    let rows = [
        (1.0, 6.534, 9.801),
        (10.0, 2.8376, 4.9354),
        (50.0, 1.577, 2.7428),
        (100.0, 1.2245, 2.1297),
        (200.0, 0.9508, 1.6536),
        (10000.0, 0.33, 0.495),
    ];
    for (r, plain, power) in rows {
        vm.world
            .runstate
            .avs
            .set_base(&Holder::Player, &rk(DR), r as f32);
        for (pw, want) in [(false, plain), (true, power)] {
            let h =
                damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), pw), false, &b).unwrap();
            println!("  DM1 R {r}: {}", h.what);
            let got = loss_of(&h.what).unwrap_or_else(|| panic!("{}", h.what));
            assert!((got - want).abs() < 1e-3, "R {r}: {got} against {want}");
            // E2's rule where E2 measured (D 6.6, R 10 to 100), DM1's
            // elsewhere.
            let e2 = !pw && (10.0..=100.0).contains(&r);
            let rule = if e2 {
                rules::DAMAGE_PHYSICAL_E2
            } else {
                rules::DAMAGE_PHYSICAL_FORMULA_DM1
            };
            assert!(h.what.contains(rule), "{}", h.what);
            assert!(
                !h.what.contains(rules::DAMAGE_PHYSICAL_OUTSIDE),
                "{}",
                h.what
            );
        }
    }
    // The multiplier is bounded, not the reduction: at R 1 0.99 x D, at R
    // 10000 0.05 x D.
    let (l1, bound1) = Formula::E2.loss(6.6, 1.0).unwrap();
    let (l2, bound2) = Formula::E2.loss(6.6, 10000.0).unwrap();
    assert!(bound1 && bound2);
    assert!((l1 - 6.6 * damage::E2_MAX).abs() < 1e-12);
    assert!((l2 - 6.6 * damage::E2_MIN).abs() < 1e-12);
    // DM1's cases only.
    assert!(damage::within_dm1(false, true, 6.6, 0.5).is_err());
    assert!(damage::within_dm1(false, true, 11.55, 10.0).is_err());
    assert!(damage::within_dm1(true, false, 6.6, 10.0).is_err());
    assert!(damage::within_dm1(false, true, 8.0, 0.0).is_err());
    // Settings read that are not DM1's: not the measured rule.
    vm.world.damage.settings = Some(Ok(Formula {
        factor: 0.25,
        ..Formula::E2
    }));
    vm.world
        .runstate
        .avs
        .set_base(&Holder::Player, &rk(DR), 200.0);
    let h = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), false), false, &b).unwrap();
    assert!(loss_of(&h.what).is_none(), "{}", h.what);
    // Unread settings: open.
    vm.world.damage.settings = Some(Err("no game setting".into()));
    let h = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), false), false, &b).unwrap();
    assert!(loss_of(&h.what).is_none(), "{}", h.what);
}

#[test]
fn dm1_worn_armour_raises_the_players_resistance_by_its_ratings() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let sw = Switches {
        melee_weapon: true,
        formula_dm1: true,
        armour_rating: true,
        ..switches()
    };
    let (mut vm, a, p) = dm1_vm(&s, &mut l, &mut host, sw);
    let wear = |vm: &mut Vm<'_>, k: u32| {
        let rs = &mut vm.world.runstate;
        rs.items.equip(
            &s,
            MAX,
            &Holder::Player,
            &key(k),
            Some(&mut rs.avs),
            &mut Used::new(),
        );
    };
    // (armour, sum, plain, power) as DM1 printed them.
    wear(&mut vm, ARM10);
    let h = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), false), false, &b).unwrap();
    println!("  DM1 armour 10: {}", h.what);
    assert!(h.what.contains("resistance 10"), "{}", h.what);
    assert!((loss_of(&h.what).unwrap() - 2.8376).abs() < 1e-3);
    assert!(h.what.contains(rules::DAMAGE_ARMOUR_RATING_DM1));
    let h = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), true), false, &b).unwrap();
    assert!((loss_of(&h.what).unwrap() - 4.9353).abs() < 1e-3);
    wear(&mut vm, ARM2);
    for (pw, want) in [(false, 2.6549), (true, 4.6176)] {
        let h = damage::attack(&mut vm, &s, a, p, &Kind::Melee(key(WPN), pw), false, &b).unwrap();
        println!("  DM1 armour 12: {}", h.what);
        assert!(h.what.contains("resistance 12"), "{}", h.what);
        assert!(
            (loss_of(&h.what).unwrap() - want).abs() < 1e-3,
            "{}",
            h.what
        );
        // D 6.6 at R 12 lies in E2's range: E2's rule; the power hit DM1's.
        let rule = if pw {
            rules::DAMAGE_PHYSICAL_FORMULA_DM1
        } else {
            rules::DAMAGE_PHYSICAL_E2
        };
        assert!(h.what.contains(rule), "{}", h.what);
    }
    // An actor other than the player wearing armour: the pending sum's.
    let who = Holder::Ref(key(A1));
    {
        let rs = &mut vm.world.runstate;
        rs.items.equip(
            &s,
            MAX,
            &who,
            &key(ARM10),
            Some(&mut rs.avs),
            &mut Used::new(),
        );
    }
    let x = crate::data::record_object(&mut vm.world, &s, &key(A2), "actor", &b).unwrap();
    vm.world.runstate.avs.set_base(&who, &rk(HP), 100.0);
    let h = damage::attack(&mut vm, &s, x, a, &Kind::Physical(8.0), false, &b).unwrap();
    assert!(h.what.contains("wears armour"), "{}", h.what);
}

#[test]
fn dm1_the_players_shots_lose_twice_the_weapon_only_under_the_fitted_switch() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let (mut vm, a, p) = dm1_vm(&s, &mut l, &mut host, switches());
    let who = Holder::Ref(key(A1));
    vm.world.runstate.avs.set_base(&who, &rk(HP), 1000.0);
    // Off by default: the player's shot is open, and so is a D the caller
    // gives at a resistance above 0.
    vm.world.runstate.avs.set_base(&who, &rk(DR), 10.0);
    let h = damage::attack(&mut vm, &s, p, a, &Kind::Weapon(key(WPN13)), false, &b).unwrap();
    assert!(h.what.contains("factor-two"), "{}", h.what);
    vm.world.damage.sw.outside_e2 = true;
    let h = damage::attack(&mut vm, &s, p, a, &Kind::Physical(26.0), false, &b).unwrap();
    assert!(loss_of(&h.what).is_none(), "{}", h.what);
    // On (pending, fitted after the data): base 13 at R 0, 10, 200.
    vm.world.damage.sw.player_factor_two = true;
    for (r, want) in [(0.0, 26.0), (10.0, 14.3165), (200.0, 4.7969)] {
        vm.world.runstate.avs.set_base(&who, &rk(DR), r as f32);
        let h = damage::attack(&mut vm, &s, p, a, &Kind::Weapon(key(WPN13)), false, &b).unwrap();
        println!("  DM1 player R {r}: {}", h.what);
        assert!(
            (loss_of(&h.what).unwrap() - want).abs() < 1e-3,
            "{}",
            h.what
        );
        assert!(h.what.contains(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO));
    }
    // Energy (typed 24): energy resistance 0, 10, 50, 100; physical 50
    // does not reduce it.
    vm.world.damage.sw.types.push(TypeRule {
        damage_type: key(EN),
        resist: key(ER),
        formula: Formula::E2,
    });
    vm.world.runstate.avs.set_base(&who, &rk(DR), 0.0);
    for (r, want) in [
        (0.0, 48.0),
        (10.0, 33.0591),
        (50.0, 18.3725),
        (100.0, 14.2657),
    ] {
        vm.world.runstate.avs.set_base(&who, &rk(ER), r as f32);
        let h = damage::attack(&mut vm, &s, p, a, &Kind::Weapon(key(WPNE24)), false, &b).unwrap();
        println!("  DM1 energy R {r}: {}", h.what);
        assert!(
            (loss_of(&h.what).unwrap() - want).abs() < 1e-3,
            "{}",
            h.what
        );
    }
    vm.world.runstate.avs.set_base(&who, &rk(ER), 0.0);
    vm.world.runstate.avs.set_base(&who, &rk(DR), 50.0);
    let h = damage::attack(&mut vm, &s, p, a, &Kind::Weapon(key(WPNE24)), false, &b).unwrap();
    assert!(
        (loss_of(&h.what).unwrap() - 48.0).abs() < 1e-9,
        "{}",
        h.what
    );
    // The shape: the loss over the loss at 0 is the multiplier at T 24.
    let m = |r: f64| Formula::E2.loss(24.0, r).unwrap().0 / 24.0;
    for (r, got) in [(10.0, 33.0591), (50.0, 18.3725), (100.0, 14.2657)] {
        assert!((got / 48.0 - m(r)).abs() < 1e-5, "{r}");
    }
}

#[test]
fn dm1_deaths_kill_and_their_events_and_the_aliased_actor_left_open() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let sw = Switches {
        death_at_zero: true,
        kill_native: true,
        events: true,
        ..switches()
    };
    let (mut vm, a, p) = dm1_vm(&s, &mut l, &mut host, sw);
    vm.world.objects[a].attached = true;
    let me = vm.instantiate(Some(a), "watcher").unwrap();
    let a4 = crate::data::record_object(&mut vm.world, &s, &key(A4), "actor", &b).unwrap();
    vm.world.fights.hits = true;
    vm.world.fights.death_events = true;
    // A quest running whose alias 0 the run filled with A4.
    let mut q = crate::quest::QuestState {
        running: Some(true),
        ..Default::default()
    };
    q.fills.insert(0, Val::Object(a4));
    vm.world.quests.states.insert(rk(QS), q);
    // Kill with the player: dead after the job, one OnDying and one
    // OnDeath, the killer as asked.
    let kill = |o, k: Val| call("kill", o, vec![k]);
    damage::native(&s, MAX, &kill(a, Val::Object(p)), &mut vm.world);
    let raised = damage::deliver(&mut vm, &s, &b).unwrap();
    assert_eq!(raised.len(), 1);
    assert!(raised[0].what.contains("killed by"), "{}", raised[0].what);
    assert_eq!(var(&vm, me, "dying"), Val::Int(1));
    assert_eq!(var(&vm, me, "deaths"), Val::Int(1));
    assert!(vm.rules.contains(rules::DAMAGE_KILL_DM1));
    assert!(vm.rules.contains(rules::DAMAGE_DEATH_EVENTS_DM1));
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, a),
        Ok((true, rules::DAMAGE_KILL_DM1))
    );
    // Kill with none on the aliased actor: open (DM1's essential one did
    // not die; the flag is not read), no event.
    damage::native(&s, MAX, &kill(a4, Val::None), &mut vm.world);
    let raised = damage::deliver(&mut vm, &s, &b).unwrap();
    assert!(raised.is_empty());
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, a4),
        Err(damage::ALIAS_HELD)
    );
    // Health to 0 by a script on an actor no alias holds: dead, killer none.
    let a3 = crate::data::record_object(&mut vm.world, &s, &key(A3), "actor", &b).unwrap();
    let who = Holder::Ref(key(A3));
    vm.world.runstate.avs.set_base(&who, &rk(HP), 0.0);
    vm.world.damage.zero.push((a3, None));
    let raised = damage::deliver(&mut vm, &s, &b).unwrap();
    assert_eq!(raised.len(), 1);
    assert!(raised[0].what.contains("no killer"), "{}", raised[0].what);
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, a3),
        Ok((true, rules::DAMAGE_DEATH_AT_ZERO_DM1))
    );
    // The player at 0: the pending rule's.
    vm.world.damage.zero.push((p, None));
    damage::deliver(&mut vm, &s, &b).unwrap();
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, p),
        Ok((true, rules::DAMAGE_DEATH_AT_ZERO))
    );
}

#[test]
fn dm1_the_dead_flag_at_the_start_and_npc_action_points_and_carry_weight() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = lib();
    let mut host = QuestHost::new(&s, MAX);
    let (mut vm, _, _) = dm1_vm(&s, &mut l, &mut host, switches());
    let a2 = crate::data::record_object(&mut vm.world, &s, &key(A2), "actor", &b).unwrap();
    let a1 = vm
        .world
        .objects
        .iter()
        .position(|o| o.key.as_deref() == Some(rk(A1).as_str()))
        .unwrap();
    // Off: the flagged actor is open.
    assert!(damage::is_dead(&s, MAX, &vm.world, a2).is_err());
    vm.world.damage.sw.dead_at_start_flag = true;
    assert_eq!(
        damage::is_dead(&s, MAX, &vm.world, a2),
        Ok((true, rules::DAMAGE_DEAD_AT_START_FLAG_DM1))
    );
    // The unflagged actor stays as before: open without the pending rule.
    assert!(damage::is_dead(&s, MAX, &vm.world, a1).is_err());
    // Condition 46 in the new-game facts.
    let mut f = StaticFacts::new_game(&s, MAX).with_dead_at_start_flag();
    assert_eq!(f.state_dead(&Party::Record(key(A2))), Ok(true));
    assert!(f.state_dead(&Party::Record(key(A1))).is_err());
    // An actor's action points and carry weight: listed + 60 + 10A and
    // listed + 200 + 10S, A and S the store's (here set by the caller: the
    // listed attribute is the pending plus-four reading's).
    let who = Holder::Ref(key(A3));
    let mut a = avs(&s);
    let mut used = Used::new();
    assert_eq!(
        a.value(&s, MAX, &who, &rk(AP), &mut used),
        Err(crate::avstore::NOT_PLAYER)
    );
    a.npc_derived = true;
    assert_eq!(
        a.value(&s, MAX, &who, &rk(AP), &mut used),
        Err(crate::avstore::NPC_ATTRIBUTE)
    );
    a.npc_plus_four = true;
    // Agility 5 + 4, strength 3 + 4.
    assert_eq!(
        a.value(&s, MAX, &who, &rk(AP), &mut used),
        Ok(50.0 + 60.0 + 90.0)
    );
    assert_eq!(
        a.value(&s, MAX, &who, &rk(CW), &mut used),
        Ok(0.0 + 200.0 + 70.0)
    );
    assert!(used.contains(&rules::AV_NPC_ACTION_POINTS_DM1));
    assert!(used.contains(&rules::AV_NPC_CARRY_WEIGHT_DM1));
    a.npc_plus_four = false;
    a.set_base(&who, &rk(AGI), 6.0);
    assert_eq!(
        a.value(&s, MAX, &who, &rk(AP), &mut used),
        Ok(50.0 + 60.0 + 60.0)
    );
    // Health stays unanswered.
    assert_eq!(
        a.value(&s, MAX, &who, &rk(HP), &mut used),
        Err(crate::avstore::NOT_PLAYER)
    );
}

#[test]
fn dm1_rules_are_registered_measured_or_pending_as_the_data_allows() {
    for r in rules::MEASURED_DM1 {
        assert!(
            matches!(rules::status(r), Some("supported" | "observed")),
            "{r}"
        );
        assert!(
            rules::MEASURED.contains(&r) && !rules::ALL.contains(&r),
            "{r}"
        );
        let row = rules::REGISTRY
            .lines()
            .find(|l| l.split('\t').next() == Some(r))
            .unwrap();
        assert!(row.contains("dm1-windows-2026-12-06.json"), "{r}");
        assert!(
            row.contains("10288e97f80ea91d086c855a870f62b86535888eccb09ed6803b060c1ec67d7b"),
            "{r}"
        );
        assert!(
            row.contains("Not tested") || row.contains("No switch"),
            "{r}"
        );
    }
    // Fitted after the data or one point: pending.
    for r in [
        rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO,
        rules::DAMAGE_RADIATION_RADS,
        rules::DAMAGE_DEATH_BY_HIT,
        rules::DAMAGE_PHYSICAL_OUTSIDE,
        rules::DAMAGE_TYPED_FORMULA,
        rules::AV_NPC_ATTRIBUTES_PLUS_FOUR,
    ] {
        assert_eq!(rules::status(r), Some("pending"), "{r}");
    }
    let row = rules::REGISTRY
        .lines()
        .find(|l| l.split('\t').next() == Some(rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO))
        .unwrap();
    assert!(row.contains("Fitted after DM1's data"));
    // DM1 refuted three of the damage step's pending rules.
    for r in [
        "damage_physical_outside_e2_v1",
        "damage_typed_formula_v1",
        "damage_kill_native_v1",
    ] {
        assert_eq!(rules::status(r), Some("refuted"), "{r}");
    }
}
