//! Optional read of the actor-value store on a user's own installation;
//! the default tests stay synthetic (`fo4-vm`'s `tests::avs`). Read-only:
//! it runs nothing, it reads the records the store starts from.
use fo4_core::{Budget, Manifest};
use fo4_play::situation::Situation;
use fo4_vm::avstore::{self, Holder, Role};

/// The words of the run's store switches: `--actor-values`, `--player-base
/// EDITOR_ID` and the six `--actor-value-role ROLE PLUGIN:OBJECTID`, from
/// the file `FO4_AV_ARGS` names (whitespace between words; kept outside the
/// repository: they name the installation's records).
fn store_words() -> Vec<String> {
    let path = std::env::var_os("FO4_AV_ARGS")
        .expect("RequiredArgs: set FO4_AV_ARGS to a file of the store's switches");
    std::fs::read_to_string(path)
        .unwrap()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

#[test]
#[ignore = "requires FO4_MANIFEST and FO4_AV_ARGS for a user's own installation; game data is not distributed"]
fn the_players_derived_values_from_the_records_and_from_a_situation_follow_e1() {
    let manifest = std::env::var("FO4_MANIFEST")
        .expect("RequiredInstallation: set FO4_MANIFEST when explicitly running this ignored test");
    let m = Manifest::load(std::path::Path::new(&manifest)).unwrap();
    let store =
        fo4_plugin::typed::Store::open(&m, &Budget::new(m.limits.max_override_memory)).unwrap();
    let max = m.limits.max_memory;
    let words = store_words();
    let out = std::env::temp_dir().join("osp-actor-values-real");
    let command = |extra: Vec<String>| {
        let mut a = vec![
            manifest.clone(),
            "new-game".into(),
            out.to_string_lossy().into(),
        ];
        a.extend(words.iter().cloned());
        a.extend(extra);
        fo4_vm::run::parse(a).unwrap()
    };
    // Level 1 with the start attributes, all from the records.
    let (mut avs, used) = command(Vec::new())
        .actor_values(&store, max)
        .unwrap()
        .expect("the store is on");
    let role = |avs: &avstore::ActorValues, r: Role| avs.roles[&r].clone();
    let mut u = avstore::Used::new();
    let level = avs.player_level.expect("the player's level from its base");
    let attr = |avs: &mut avstore::ActorValues, r: Role, u: &mut avstore::Used| {
        let k = role(avs, r);
        avs.value(&store, max, &Holder::Player, &k, u).unwrap()
    };
    let (s, e, a) = (
        attr(&mut avs, Role::Strength, &mut u),
        attr(&mut avs, Role::Endurance, &mut u),
        attr(&mut avs, Role::Agility, &mut u),
    );
    println!(
        "start: level {level}, strength {s}, endurance {e}, agility {a} (rules {used:?} {u:?})"
    );
    println!("start: {}", avstore::player_line(&mut avs, &store, max));
    let check = |avs: &mut avstore::ActorValues, l: i32, s: f32, e: f32, a: f32, from: &str| {
        let mut u = avstore::Used::new();
        for (r, x) in [
            (Role::Health, e),
            (Role::ActionPoints, a),
            (Role::CarryWeight, s),
        ] {
            let k = role(avs, r);
            let got = avs.value(&store, max, &Holder::Player, &k, &mut u).unwrap();
            let want = avstore::e1(r, f64::from(l), f64::from(x)).unwrap();
            println!(
                "{from}: level {l}, {} {got} (E1 {want}, attribute {x}, residual {:e})",
                r.word(),
                f64::from(got) - want
            );
            assert!((f64::from(got) - want).abs() < 1e-3);
        }
    };
    check(&mut avs, level, s, e, a, "start");
    // Synthetic situations: a level and the three attributes set, through
    // the situation file's directives and the run's switches they expand to.
    for (l, s, e, a) in [
        (2, 1.0, 1.0, 1.0),
        (5, 3.0, 4.0, 2.0),
        (20, 6.0, 7.0, 8.0),
        (50, 10.0, 10.0, 10.0),
    ] {
        let probe = avs.clone();
        let mut text = format!("osp-situation 1\nlabel levels\nlevel {l}\n");
        for (r, x) in [
            (Role::Strength, s),
            (Role::Endurance, e),
            (Role::Agility, a),
        ] {
            text.push_str(&format!("av player {} {x}\n", role(&probe, r)));
        }
        let sit = Situation::parse("levels.txt", &text).unwrap();
        for j in sit.jump_lines(fo4_play::situation::Given::of(&words)) {
            if j.contains("level") || j.contains(" av ") {
                println!("situation: {j}");
            }
        }
        // The store's words give --actor-values: the jump adds no switch.
        let extra = sit
            .expand(words.clone(), &out)
            .unwrap()
            .split_off(words.len());
        let (mut got, _) = command(extra)
            .actor_values(&store, max)
            .unwrap()
            .expect("the store is on");
        assert_eq!(got.player_level, Some(l));
        check(&mut got, l, s as f32, e as f32, a as f32, "situation");
        println!("situation: {}", avstore::player_line(&mut got, &store, max));
    }
}
