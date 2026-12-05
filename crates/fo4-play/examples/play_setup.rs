#![forbid(unsafe_code)]
//! Writes, from a person's own game data and outside the repository, the
//! files the play of the opening reads (`fo4_play::setup`, `spec/play.md`,
//! The local files from the person's own data):
//! `play_setup DATA_FOLDER OUT_FOLDER [--accept-unmeasured]`.
//!
//! OUT_FOLDER gets `manifest.json`, `opening.local.args`, `opening.run.args`,
//! `MISSING.txt`, `setup.txt` and an empty `out/` for the run's outputs. The
//! game's folder is only read. The same data gives the same bytes.
use fo4_core::{Budget, Manifest};
use fo4_play::setup;
use fo4_plugin::{actor::Context, quest::Quest, typed::Store, FormKey};
use std::path::Path;

type E = Box<dyn std::error::Error>;

const USAGE: &str = "play_setup DATA_FOLDER OUT_FOLDER [--accept-unmeasured]\n\
  DATA_FOLDER: the game's Data folder (the one holding Fallout4.esm); only read.\n\
  OUT_FOLDER: a folder outside the game's folder and outside any Git repository; made if absent.";

fn write(dir: &Path, name: &str, text: &str) -> Result<(), E> {
    std::fs::write(dir.join(name), text)
        .map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
    Ok(())
}

fn run() -> Result<(), E> {
    let mut accept = false;
    let mut pos = Vec::new();
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--accept-unmeasured" => accept = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            s if s.starts_with("--") => return Err(format!("unknown switch {s}\n{USAGE}").into()),
            _ => pos.push(a),
        }
    }
    let [data, out] = pos.as_slice() else {
        return Err(USAGE.into());
    };
    let data =
        fo4_core::canonical(Path::new(data)).map_err(|e| format!("the data folder {data}: {e}"))?;
    let out = setup::out_folder(Path::new(out), &data)?;
    let inst = setup::Installation::read(&data, setup::LANGUAGE, accept)?;
    let manifest = out.join("manifest.json");
    write(&out, "manifest.json", &inst.manifest())?;

    // The rule over the records: read every winning quest of the manifest
    // just written.
    let m = Manifest::load(&manifest)?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let winners: Vec<FormKey> = store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"QUST")
        .map(|w| store.overrides().form_key(w.key, store.order()))
        .collect();
    let mut quests: Vec<(FormKey, Quest)> = Vec::new();
    let mut unread = 0u64;
    for k in winners {
        let b = Budget::new(m.limits.max_memory);
        let Some((r, plugin)) = store.raw_with_plugin(&k, &b)? else {
            unread += 1;
            continue;
        };
        let ctx = Context {
            order: store.order(),
            plugin,
        };
        match Quest::read(&r, ctx, &b) {
            Ok(q) => quests.push((k, q)),
            Err(_) => unread += 1,
        }
    }
    if unread > 0 {
        return Err(format!(
            "{unread} quest records could not be read: this data is not the layout this project knows"
        )
        .into());
    }
    let fn70 = setup::log_entry_function_quests(quests.iter().map(|(k, q)| (k, q)), 70);

    let run_file = out.join("opening.run.args");
    let run_out = out.join("out");
    std::fs::create_dir_all(&run_out).map_err(|e| format!("{}: {e}", run_out.display()))?;
    write(&out, "opening.run.args", &setup::run_args(&fn70))?;
    write(
        &out,
        "opening.local.args",
        &setup::local_args(&manifest, &data, &run_file, &run_out),
    )?;
    write(&out, "MISSING.txt", &setup::missing_text())?;
    write(&out, "setup.txt", &setup::setup_text(&inst, &fn70, accept))?;
    println!(
        "play_setup: wrote {} ({} masters, {} archives; {} quests by the function-70 rule).",
        out.display(),
        inst.masters.len(),
        inst.archives.len(),
        fn70.len()
    );
    println!(
        "Not written ({} items, MISSING.txt): the opening's start, the start pose and track, and the acts the\n\
         earlier runs gave by hand. The play cannot start from these files alone; opening.local.args says so.",
        setup::MISSING.len()
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("play_setup: {e}");
        std::process::exit(1);
    }
}
