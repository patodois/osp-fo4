#![forbid(unsafe_code)]
//! A placed reference's stored record for measurement notes:
//! `ref_probe MANIFEST KEY...` prints, for each key, the winning record's
//! type and flag word and each subrecord's signature, size and bytes (the
//! first 48), then the same for its base (NAME). Output goes to standard
//! output; it is never versioned.
use fo4_core::{Budget, Manifest};
use fo4_plugin::typed::Store;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn show(store: &Store, k: &fo4_plugin::FormKey, b: &Budget) -> Result<(), E> {
    let Some((r, plugin)) = store.raw_with_plugin(k, b)? else {
        println!("{}: no winning record", fo4_scene::timeline::key_text(k));
        return Ok(());
    };
    println!(
        "{} {} flags {:08x} (plugin {plugin})",
        fo4_scene::timeline::key_text(k),
        String::from_utf8_lossy(&r.signature),
        r.flags
    );
    for s in &r.subrecords {
        let d = r.data(s);
        let hex: Vec<String> = d.iter().take(48).map(|x| format!("{x:02x}")).collect();
        println!(
            "  {} {} {}",
            String::from_utf8_lossy(&s.signature),
            d.len(),
            hex.join("")
        );
    }
    Ok(())
}

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "ref_probe MANIFEST KEY...";
    if a.len() < 2 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    for s in &a[1..] {
        let k = fo4_vm::player::parse_key(s).ok_or(usage)?;
        show(&store, &k, &b)?;
        if let Some(base) = fo4_vm::bind::base_of(&store, &k, &b)? {
            print!("  base: ");
            show(&store, &base, &b)?;
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ref_probe: {e}");
        std::process::exit(1);
    }
}
