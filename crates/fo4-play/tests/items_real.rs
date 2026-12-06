//! Optional read of the inventory model on a user's own installation; the
//! default tests stay synthetic (`fo4-vm`'s `tests::items`). Read-only: it
//! runs nothing, it starts holders' inventories from the records and prints
//! counts only (no record ids, names or editor ids).
use fo4_core::{Budget, Manifest};
use fo4_play::situation::Situation;
use fo4_vm::avstore::Holder;
use fo4_vm::invstore::{self, Inventories, Used};
use std::collections::BTreeMap;

/// The words of the run's store switches: `--actor-values`, `--player-base
/// EDITOR_ID` and the six `--actor-value-role ROLE PLUGIN:OBJECTID`, from
/// the file `FO4_AV_ARGS` names (kept outside the repository: they name
/// the installation's records).
fn store_words() -> Vec<String> {
    let path = std::env::var_os("FO4_AV_ARGS")
        .expect("RequiredArgs: set FO4_AV_ARGS to a file of the store's switches");
    std::fs::read_to_string(path)
        .unwrap()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// IT1's, C1's and AM1's readings for every configuration (`FO4_ITEM_SWITCHES`, words;
/// optional, none by default).
fn item_switches() -> Vec<String> {
    std::env::var("FO4_ITEM_SWITCHES")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// How many holders of one kind start determined, with some items open,
/// or with every count open (by reason).
#[derive(Default)]
struct Tally {
    holders: u64,
    determined: u64,
    some_open: u64,
    all_open: BTreeMap<&'static str, u64>,
    items: u64,
    open_items: u64,
    /// Holders with at least one item open for this reason.
    open_why: BTreeMap<&'static str, u64>,
    /// Holders whose every ammo count is open, by reason
    /// (`--item-listed-weapon-ammo`, `--item-weapon-own-ammo`, an unread
    /// ammunition list under `--item-weapon-ammo-list`).
    ammo_open: BTreeMap<&'static str, u64>,
    /// Holders given draws of a weapon's ammunition list
    /// (`--item-weapon-ammo-list`), and the draws.
    ammo_drawn: u64,
    ammo_draws: u64,
    /// Holders holding some ammo whose every ammo count is determined; and
    /// holders with an ammo form open (any reason).
    ammo_known: u64,
    ammo_some_open: u64,
    /// Holders whose own record's items are all determined and the forms
    /// it does not name open (`--item-template-inventory-own`).
    own_determined: u64,
    /// Holders whose forms their record does not name are open, by reason.
    others_open: BTreeMap<&'static str, u64>,
}

impl Tally {
    fn add(&mut self, inv: &invstore::Inv, is_ammo: &dyn Fn(&str) -> bool) {
        self.holders += 1;
        if inv.ammo_draws > 0 {
            self.ammo_drawn += 1;
            self.ammo_draws += inv.ammo_draws;
        }
        if inv.all_open.is_none() && inv.ammo_open.is_none() {
            if inv.open.keys().any(|k| is_ammo(k)) {
                self.ammo_some_open += 1;
            } else if inv.counts.iter().any(|(k, n)| *n > 0 && is_ammo(k)) {
                self.ammo_known += 1;
            }
        }
        // A holder whose every ammo count is open has items open: it is not
        // determined (before seeded-draws it was counted so).
        let none_open = inv.open.is_empty() && inv.ammo_open.is_none();
        match inv.all_open {
            Some(why) => *self.all_open.entry(why).or_default() += 1,
            None if none_open && inv.others_open.is_none() => self.determined += 1,
            None if none_open => self.own_determined += 1,
            None => self.some_open += 1,
        }
        if let Some(why) = inv.others_open {
            *self.others_open.entry(why).or_default() += 1;
        }
        self.items += inv.counts.values().filter(|n| **n > 0).count() as u64;
        self.open_items += inv.open.len() as u64;
        if let Some(why) = inv.ammo_open {
            *self.ammo_open.entry(why).or_default() += 1;
        }
        let whys: std::collections::BTreeSet<&'static str> = inv.open.values().copied().collect();
        for why in whys {
            *self.open_why.entry(why).or_default() += 1;
        }
    }
    fn print(&self, what: &str) {
        println!(
            "{what}: {} holders, {} determined, {} with some items open, {} all open; {} items held, {} open",
            self.holders,
            self.determined,
            self.some_open,
            self.all_open.values().sum::<u64>(),
            self.items,
            self.open_items
        );
        for (why, n) in &self.all_open {
            println!("{what}: all open, {n}: {why}");
        }
        if self.own_determined > 0 {
            println!(
                "{what}: own record's items all determined, forms it does not name open, {}",
                self.own_determined
            );
        }
        for (why, n) in &self.others_open {
            println!("{what}: forms the record does not name open, {n}: {why}");
        }
        for (why, n) in &self.open_why {
            println!("{what}: holders with an item open, {n}: {why}");
        }
        for (why, n) in &self.ammo_open {
            println!("{what}: holders whose ammo counts are open, {n}: {why}");
        }
        println!(
            "{what}: ammo: holders holding ammo with every ammo count determined {}, holders with an ammo form open {}, holders given draws of a weapon's ammunition list {} ({} draws)",
            self.ammo_known, self.ammo_some_open, self.ammo_drawn, self.ammo_draws
        );
    }
}

#[test]
#[ignore = "requires FO4_MANIFEST and FO4_AV_ARGS for a user's own installation; game data is not distributed"]
fn holders_start_from_their_records_and_a_situation_sets_a_count() {
    let manifest = std::env::var("FO4_MANIFEST")
        .expect("RequiredInstallation: set FO4_MANIFEST when explicitly running this ignored test");
    let m = Manifest::load(std::path::Path::new(&manifest)).unwrap();
    let store =
        fo4_plugin::typed::Store::open(&m, &Budget::new(m.limits.max_override_memory)).unwrap();
    let max = m.limits.max_memory;
    let b = Budget::new(max);
    let words = store_words();
    let out = std::env::temp_dir().join("osp-items-real");
    let command = |extra: Vec<String>| {
        let mut a = vec![
            manifest.clone(),
            "new-game".into(),
            out.to_string_lossy().into(),
        ];
        a.extend(words.iter().cloned());
        a.push("--inventories".into());
        a.extend(extra);
        a.extend(item_switches());
        fo4_vm::run::parse(a).unwrap()
    };
    let start = |extra: Vec<String>| {
        let c = command(extra);
        let (mut avs, _) = c
            .actor_values(&store, max)
            .unwrap()
            .expect("the store is on");
        let (inv, _) = c
            .inventories(&store, max, &mut avs)
            .unwrap()
            .expect("the model is on");
        (inv, avs)
    };
    // The placed containers and actors, in the store's order.
    let mut containers = Vec::new();
    let mut actors = Vec::new();
    for w in store.winners().filter(|w| !w.deleted) {
        let k = store.overrides().form_key(w.key, store.order());
        if w.signature == *b"ACHR" {
            actors.push(k);
        } else if w.signature == *b"REFR" {
            let base = fo4_vm::bind::base_of(&store, &k, &b).ok().flatten();
            if base.is_some_and(|x| store.signature(&x) == Some(*b"CONT")) {
                containers.push(k);
            }
        }
    }
    let is_ammo =
        |k: &str| fo4_vm::data::key_record(k).and_then(|f| store.signature(&f)) == Some(*b"AMMO");
    for seed in [None, Some(1u64)] {
        let extra = match seed {
            Some(n) => vec!["--item-leveled-seed".into(), n.to_string()],
            None => Vec::new(),
        };
        let (mut inv, mut avs): (Inventories, _) = start(extra);
        let tag = match seed {
            Some(n) => format!("seed {n} (declared random source, not the game's draw)"),
            None => "no seed".to_string(),
        };
        let mut used = Used::new();
        let p = inv.held(&store, max, &Holder::Player, Some(&mut avs), &mut used);
        let mut t = Tally::default();
        t.add(&p, &is_ammo);
        t.print(&format!("{tag}: player"));
        println!(
            "{tag}: player worn {}, worn open {}",
            p.worn.len(),
            p.worn_open.len()
        );
        println!(
            "{tag}: {}",
            invstore::player_weight_line(&mut inv, &mut avs, &store, max)
        );
        for (what, list) in [("containers", &containers), ("actors", &actors)] {
            let mut t = Tally::default();
            for k in list.iter() {
                let i = inv.held(
                    &store,
                    max,
                    &Holder::Ref(k.clone()),
                    Some(&mut avs),
                    &mut used,
                );
                t.add(&i, &is_ammo);
            }
            t.print(&format!("{tag}: {what}"));
        }
        // Containers whose record holds only fixed entries (no leveled
        // list): IT1 found a never-opened one's weight and value equal to
        // the sums over those entries (inventory_unopened_container_sums_it1_v1).
        // Its own rule set: the configuration's rules line stays as it was.
        let mut sums_used = Used::new();
        let (mut fixed, mut summed) = (0u64, 0u64);
        for k in &containers {
            let only_fixed = fo4_vm::bind::base_of(&store, k, &b)
                .ok()
                .flatten()
                .and_then(|base| store.raw_with_plugin(&base, &b).ok().flatten())
                .and_then(|(r, p)| fo4_plugin::items::item_entries(&r, store.order(), p, &b).ok())
                .is_some_and(|es| {
                    es.iter().all(|e| {
                        e.item
                            .as_ref()
                            .is_some_and(|i| store.signature(i) != Some(*b"LVLI"))
                    })
                });
            if !only_fixed {
                continue;
            }
            fixed += 1;
            let h = Holder::Ref(k.clone());
            let w = inv.carried_weight(&store, max, &h, Some(&mut avs), &mut sums_used);
            let v = inv.held_value(&store, max, &h, Some(&mut avs), &mut sums_used);
            summed += u64::from(w.is_ok() && v.is_ok());
        }
        println!("{tag}: containers whose record holds only fixed entries {fixed}, weight and value both summed from the records {summed}");
        println!("{tag}: draws {}", inv.draws.len());
        println!("{tag}: rules {used:?}");
    }
    // A situation's item line sets the player's count of an item it holds
    // (the first, in key order) to 7, through the switches it expands to.
    let (mut inv0, mut avs0) = start(Vec::new());
    let mut used = Used::new();
    let p = inv0.held(&store, max, &Holder::Player, Some(&mut avs0), &mut used);
    let item = p
        .counts
        .keys()
        .next()
        .expect("the player holds an item at the start")
        .clone();
    let sit = Situation::parse(
        "items.txt",
        &format!("osp-situation 1\nlabel items\nitem player {item} 7\n"),
    )
    .unwrap();
    let given = fo4_play::situation::Given::of(&words);
    let applied = sit
        .jump_lines(given)
        .iter()
        .filter(|j| j.starts_with("JUMP applied: item "))
        .count();
    println!("situation: {applied} item line applied");
    assert_eq!(applied, 1);
    // The jump turns the model on itself (its last switch); `start` gives
    // the store's words and --inventories already.
    let mut extra = sit
        .expand(words.clone(), &out)
        .unwrap()
        .split_off(words.len());
    assert_eq!(extra.pop().as_deref(), Some("--inventories"));
    let (mut got, mut avs) = start(extra);
    let n = got
        .count(
            &store,
            max,
            &Holder::Player,
            &item,
            Some(&mut avs),
            &mut used,
        )
        .unwrap();
    println!("situation: the player's count of the item after the line: {n}");
    assert_eq!(n, 7);
}
