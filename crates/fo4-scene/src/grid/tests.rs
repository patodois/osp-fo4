//! Synthetic plugins only: a world of exterior cells, each with placed
//! references, and an interior cell.
use super::*;
use crate::RuleLevel;
use fo4_core::{Game, Limits, Manifest, PluginSpec, TestDir};
use fo4_plugin::typed::{Child, Store};

fn sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = sig.to_vec();
    v.extend((data.len() as u16).to_le_bytes());
    v.extend(data);
    v
}
fn record(sig: &[u8; 4], id: u32, flags: u32, data: &[u8]) -> Vec<u8> {
    let mut v = sig.to_vec();
    for n in [data.len() as u32, flags, id, 0] {
        v.extend(n.to_le_bytes());
    }
    v.extend(131u16.to_le_bytes());
    v.extend(0u16.to_le_bytes());
    v.extend(data);
    v
}
fn group(kind: u32, label: u32, data: &[u8]) -> Vec<u8> {
    let mut v = b"GRUP".to_vec();
    v.extend((data.len() as u32 + 24).to_le_bytes());
    v.extend(label.to_le_bytes());
    v.extend(kind.to_le_bytes());
    v.extend([0; 8]);
    v.extend(data);
    v
}
fn reference(id: u32) -> Vec<u8> {
    let mut r = sub(b"NAME", &0x801u32.to_le_bytes());
    let mut tr = Vec::new();
    for f in [1.0f32, 2., 3., 0., 0., 0.] {
        tr.extend(f.to_le_bytes());
    }
    r.extend(sub(b"DATA", &tr));
    record(b"REFR", id, 0, &r)
}
/// An exterior cell at grid (x, y) with `refs` placed references.
fn cell(id: u32, x: i32, y: i32, refs: u32) -> Vec<u8> {
    let mut c = sub(b"EDID", format!("Ext{id:x}\0").as_bytes());
    let mut xclc = x.to_le_bytes().to_vec();
    xclc.extend(y.to_le_bytes());
    xclc.extend(0u32.to_le_bytes());
    c.extend(sub(b"XCLC", &xclc));
    let mut out = record(b"CELL", id, 0, &c);
    if refs > 0 {
        let children: Vec<u8> = (1..=refs).flat_map(|k| reference(id + k)).collect();
        out.extend(group(6, id, &group(9, id, &children)));
    }
    out
}
struct Fixture {
    _temp: TestDir,
    manifest: Manifest,
}
/// Centre (0, 0) with two references; east (1, 0) with one; north (0, 1)
/// with three; west (-1, 0) claimed by two cells; (2, 2) with one; a far
/// cell at (5, 5); and an interior cell.
fn fixture() -> Fixture {
    let cells = [
        cell(0x810, 0, 0, 2),
        cell(0x820, 1, 0, 1),
        cell(0x830, 0, 1, 3),
        cell(0x840, -1, 0, 1),
        cell(0x850, -1, 0, 1),
        cell(0x860, 2, 2, 1),
        cell(0x870, 5, 5, 1),
    ]
    .concat();
    let world = [
        record(b"WRLD", 0x800, 0, &sub(b"EDID", b"World\0")),
        group(1, 0x800, &group(4, 0, &group(5, 0, &cells))),
    ]
    .concat();
    let mut interior = sub(b"EDID", b"Room\0");
    interior.extend(sub(b"DATA", &1u16.to_le_bytes()));
    let mut body = group(
        0,
        u32::from_le_bytes(*b"STAT"),
        &record(b"STAT", 0x801, 0, &[]),
    );
    body.extend(group(0, u32::from_le_bytes(*b"WRLD"), &world));
    body.extend(group(
        0,
        u32::from_le_bytes(*b"CELL"),
        &group(2, 0, &group(3, 0, &record(b"CELL", 0x8a0, 0, &interior))),
    ));
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(0u32.to_le_bytes());
    hedr.extend(0x900u32.to_le_bytes());
    let mut plugin = record(b"TES4", 0, 1, &sub(b"HEDR", &hedr));
    plugin.extend(body);
    let temp = TestDir::new("scene-grid");
    let root = temp.join("Data");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("base.esm"), plugin).unwrap();
    let manifest = Manifest {
        game: Game::Fallout4,
        archive_invalidation: None,
        root,
        language: "english".into(),
        plugins: vec![PluginSpec {
            name: "base.esm".into(),
            path: "base.esm".into(),
        }],
        mounts: vec![],
        required_masters: vec![],
        excluded: vec![],
        build: Some("synthetic".into()),
        limits: Limits::default(),
    };
    Fixture {
        _temp: temp,
        manifest,
    }
}
fn key(id: u32) -> FormKey {
    FormKey {
        plugin: "base.esm".into(),
        object_id: id,
    }
}
fn budget() -> Budget {
    Budget::new(256 << 20)
}

#[test]
fn offsets_put_the_first_ring_first_and_cover_the_square() {
    assert!(offsets(0).is_empty());
    assert_eq!(offsets(1), RING_1.to_vec());
    for r in 1..=MAX_RADIUS {
        let o = offsets(r);
        let side = 2 * r as usize + 1;
        assert_eq!(o.len(), side * side - 1);
        let mut sorted = o.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), o.len());
        assert!(o.iter().all(|p| p[0].abs().max(p[1].abs()) <= r as i32));
        assert!(!o.contains(&[0, 0]));
    }
    // Rings grow outwards; within a ring, south to north, west to east.
    let o = offsets(2);
    assert_eq!(&o[8..11], &[[-2, -2], [-1, -2], [0, -2]]);
    assert_eq!(o[o.len() - 1], [2, 2]);
}

#[test]
fn neighbours_are_found_by_grid_in_the_same_world() {
    let f = fixture();
    let b = budget();
    let store = Store::open(&f.manifest, &b).unwrap();
    let a = around(&store, &key(0x810), 1, &b).unwrap();
    assert!(a.searched);
    assert_eq!(a.grid, Some([0, 0]));
    assert_eq!(a.cells_scanned, 6);
    assert_eq!(a.same_grid_cells, 0);
    assert_eq!(a.neighbours.len(), 8);
    let at = |o: [i32; 2]| a.neighbours.iter().find(|n| n.offset == o).unwrap();
    assert_eq!(at([1, 0]).outcome, "cell");
    assert_eq!(at([1, 0]).cell, Some(key(0x820)));
    assert_eq!(at([0, 1]).cell, Some(key(0x830)));
    assert_eq!(at([-1, 0]).outcome, "ambiguous_grid");
    assert_eq!(at([-1, 0]).cell, None);
    assert_eq!(at([1, 1]).outcome, "no_cell");
    // Radius 2 reaches (2, 2), never (5, 5).
    let a2 = around(&store, &key(0x810), 2, &b).unwrap();
    assert_eq!(a2.neighbours.len(), 24);
    let found: Vec<_> = a2
        .neighbours
        .iter()
        .filter_map(|n| n.cell.clone())
        .collect();
    assert_eq!(found, vec![key(0x820), key(0x830), key(0x860)]);
    // Radius 0, an interior cell and a radius above the limit.
    let a0 = around(&store, &key(0x810), 0, &b).unwrap();
    assert!(!a0.searched && a0.neighbours.is_empty() && a0.cells_scanned == 0);
    let room = around(&store, &key(0x8a0), 1, &b).unwrap();
    assert!(!room.searched && room.grid.is_none() && room.world.is_none());
    let e = around(&store, &key(0x810), MAX_RADIUS + 1, &b).unwrap_err();
    assert_eq!(e.code, "InvalidGridRadius");
}

#[test]
fn a_cells_grid_is_read_once_and_kept_by_the_store() {
    let f = fixture();
    let b = budget();
    let store = Store::open(&f.manifest, &b).unwrap();
    assert_eq!(store.kept_cell_grids(), 0);
    let first = around(&store, &key(0x810), 2, &b).unwrap();
    // The centre and the six other exterior cells; nothing for the interior.
    assert_eq!(store.kept_cell_grids(), 7);
    assert_eq!(store.kept_cell_grid(&key(0x870)), Some(Some([5, 5])));
    assert_eq!(store.kept_cell_grid(&key(0x8a0)), None);
    assert_eq!(grid_of(&store, &key(0x8a0), &b).unwrap(), None);
    assert_eq!(store.kept_cell_grids(), 7);
    // Kept answers give the same search.
    let again = around(&store, &key(0x810), 2, &b).unwrap();
    assert_eq!(format!("{first:?}"), format!("{again:?}"));
    assert_eq!(store.kept_cell_grids(), 7);
    let g = world_grid(&store, &key(0x810), &b).unwrap();
    assert_eq!(g.cells_scanned, 6);
    assert_eq!(g.at([-1, 0]), (None, "ambiguous_grid"));
    // A kept answer is what the record says, not a fresh read: a kept
    // square stands even under a budget too small to read the cell.
    let none = Budget::new(0);
    assert_eq!(grid_of(&store, &key(0x820), &none).unwrap(), Some([1, 0]));
    let fresh = Store::open(&f.manifest, &b).unwrap();
    assert!(grid_of(&fresh, &key(0x820), &none).is_err());
    assert_eq!(fresh.kept_cell_grids(), 0);
}

#[test]
fn the_scene_takes_the_references_of_every_cell_around() {
    let f = fixture();
    let b = budget();
    let store = Store::open(&f.manifest, &b).unwrap();
    let vfs = fo4_vfs::Vfs::mount(&f.manifest, &b).unwrap();
    let mut loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, &b);
    let mut scene = loader.cell(&key(0x810), &b).unwrap();
    assert_eq!(scene.instances.len(), 2);
    let a = around(&store, &key(0x810), 1, &b).unwrap();
    let loads = absorb_around(&mut loader, &mut scene, &a, &b).unwrap();
    assert_eq!(loads.len(), 9);
    assert_eq!((loads[0].offset, loads[0].instances), ([0, 0], 2));
    let total: usize = loads.iter().map(|l| l.instances).sum();
    assert_eq!(total, 6);
    assert_eq!(scene.instances.len(), 6);
    // The centre's record is kept; the ambiguous grid adds nothing.
    assert_eq!(scene.cell.key, key(0x810));
    let west = loads.iter().find(|l| l.offset == [-1, 0]).unwrap();
    assert_eq!((west.outcome, west.instances), ("ambiguous_grid", 0));
    let mut refs: Vec<u32> = scene
        .instances
        .iter()
        .map(|i| i.reference.key.object_id)
        .collect();
    refs.sort_unstable();
    assert_eq!(refs, vec![0x811, 0x812, 0x821, 0x831, 0x832, 0x833]);
    // Radius 0: the scene is unchanged.
    let mut alone = loader.cell(&key(0x810), &b).unwrap();
    let a0 = around(&store, &key(0x810), 0, &b).unwrap();
    let loads = absorb_around(&mut loader, &mut alone, &a0, &b).unwrap();
    assert_eq!(loads.len(), 1);
    assert_eq!(alone.instances.len(), 2);
}

/// A placed reference at `pos`.
fn reference_at(id: u32, pos: [f32; 3]) -> Vec<u8> {
    let mut r = sub(b"NAME", &0x801u32.to_le_bytes());
    let mut tr = Vec::new();
    for f in [pos[0], pos[1], pos[2], 0., 0., 0.] {
        tr.extend(f.to_le_bytes());
    }
    r.extend(sub(b"DATA", &tr));
    record(b"REFR", id, 0, &r)
}

/// The world's persistent cell holds two persistent references: one in
/// the centre's square (0, 0), one far away in square (12, 12).
fn persistent_fixture() -> (TestDir, fo4_core::Manifest) {
    let mut persistent = record(b"CELL", 0x8b0, 0, &sub(b"EDID", b"Persistent\0"));
    let kids = [
        reference_at(0x8b1, [100.0, 200.0, 0.0]),
        reference_at(0x8b2, [50_000.0, 50_000.0, 0.0]),
    ]
    .concat();
    persistent.extend(group(6, 0x8b0, &group(8, 0x8b0, &kids)));
    let cells = [cell(0x810, 0, 0, 2), cell(0x820, 1, 0, 1)].concat();
    let mut children = persistent;
    children.extend(group(4, 0, &group(5, 0, &cells)));
    let world = [
        record(b"WRLD", 0x800, 0, &sub(b"EDID", b"World\0")),
        group(1, 0x800, &children),
    ]
    .concat();
    let mut body = group(
        0,
        u32::from_le_bytes(*b"STAT"),
        &record(b"STAT", 0x801, 0, &[]),
    );
    body.extend(group(0, u32::from_le_bytes(*b"WRLD"), &world));
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(0u32.to_le_bytes());
    hedr.extend(0x900u32.to_le_bytes());
    let mut plugin = record(b"TES4", 0, 1, &sub(b"HEDR", &hedr));
    plugin.extend(body);
    let temp = TestDir::new("scene-grid-persistent");
    let root = temp.join("Data");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("base.esm"), plugin).unwrap();
    let mut manifest = fixture().manifest;
    manifest.root = root;
    (temp, manifest)
}

/// W2g: a world's persistent references are read once and kept by the
/// store; a second square's question is answered from them, the same as
/// a fresh store's.
#[test]
fn a_worlds_persistent_references_are_read_once() {
    let (_temp, manifest) = persistent_fixture();
    let b = budget();
    let store = Store::open(&manifest, &b).unwrap();
    assert_eq!(store.kept_world_persistent(), 0);
    let first = persistent_in(&store, &key(0x800), &[[0, 0]], &b).unwrap();
    assert_eq!(store.kept_world_persistent(), 1);
    let kept = store.world_persistent(&key(0x800), &b).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &kept,
        &store.world_persistent(&key(0x800), &b).unwrap()
    ));
    for squares in [&[[0, 0]][..], &[[5, 5], [0, 0]], &[[9, 9]]] {
        let fresh = Store::open(&manifest, &b).unwrap();
        let a = persistent_in(&store, &key(0x800), squares, &b).unwrap();
        let f = persistent_in(&fresh, &key(0x800), squares, &b).unwrap();
        let keys = |v: &(Vec<Child>, Vec<Child>)| {
            (
                v.0.iter().map(|k| k.key.clone()).collect::<Vec<_>>(),
                v.1.iter().map(|k| k.key.clone()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(keys(&a), keys(&f));
    }
    assert_eq!(store.kept_world_persistent(), 1);
    assert_eq!(first.0.len(), 1);
}

#[test]
fn the_persistent_references_of_the_loaded_squares_join_the_scene_once() {
    let (_temp, manifest) = persistent_fixture();
    let b = budget();
    let store = Store::open(&manifest, &b).unwrap();
    let vfs = fo4_vfs::Vfs::mount(&manifest, &b).unwrap();
    let mut loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, &b);
    let mut scene = loader.cell(&key(0x810), &b).unwrap();
    let a = around(&store, &key(0x810), 1, &b).unwrap();
    absorb_around(&mut loader, &mut scene, &a, &b).unwrap();
    assert_eq!(scene.instances.len(), 3);
    let (active, disabled) = persistent_in(&store, &key(0x800), &[[0, 0]], &b).unwrap();
    assert_eq!(
        active.iter().map(|k| k.key.object_id).collect::<Vec<_>>(),
        [0x8b1]
    );
    assert!(disabled.is_empty());
    let j = absorb_persistent(&mut loader, &mut scene, &a, &b).unwrap();
    assert_eq!((j.added, j.disabled, j.already, j.failed), (1, 0, 0, 0));
    assert_eq!(scene.instances.len(), 4);
    assert!(scene
        .instances
        .iter()
        .any(|i| i.reference.key == key(0x8b1)));
    assert!(!scene
        .instances
        .iter()
        .any(|i| i.reference.key == key(0x8b2)));
    // Joined again: already there, nothing added.
    let j = absorb_persistent(&mut loader, &mut scene, &a, &b).unwrap();
    assert_eq!((j.added, j.already), (0, 1));
    assert_eq!(scene.instances.len(), 4);
}

/// code-4b F03: a persistent reference whose instance runs out of budget
/// is the budget's error, not a reference counted as failed.
#[test]
fn a_persistent_reference_short_of_budget_is_an_error_not_a_failed_reference() {
    let (_temp, manifest) = persistent_fixture();
    let b = budget();
    let store = Store::open(&manifest, &b).unwrap();
    let vfs = fo4_vfs::Vfs::mount(&manifest, &b).unwrap();
    let mut refused = 0;
    let mut scope = 0u64;
    loop {
        let mut loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, &b);
        let mut scene = loader.cell(&key(0x810), &b).unwrap();
        let a = around(&store, &key(0x810), 1, &b).unwrap();
        absorb_around(&mut loader, &mut scene, &a, &b).unwrap();
        let root = Budget::new(256 << 20).with_scope_limit(scope);
        match absorb_persistent(&mut loader, &mut scene, &a, &root) {
            Ok(j) => {
                assert_eq!((j.added, j.failed), (1, 0), "scope {scope}");
                break;
            }
            Err(e) => {
                assert_eq!(e.code, "LimitExceeded");
                refused += 1;
            }
        }
        assert!(scope < 1 << 24, "no scope loads it");
        scope += 64;
    }
    assert!(refused > 0);
}

/// Review follow-up: of a persistent reference's instance errors only the
/// budget's own refusals end the join; a limit of the data read (or any
/// other error) is the reference's, counted as failed.
#[test]
fn only_the_budgets_own_refusal_ends_the_persistent_join() {
    let root = Budget::new(1 << 20).with_scope_limit(256);
    let scope = root.child();
    // The scope's own limit and the root's ceiling: the load's.
    let past_scope = scope.charge(512, "test", 0).unwrap_err();
    assert_eq!(past_scope.code, "LimitExceeded");
    assert!(reference_error(past_scope, &scope).is_err());
    let past_ceiling = Budget::new(64).charge(128, "test", 0).unwrap_err();
    assert!(reference_error(past_ceiling, &Budget::new(64)).is_err());
    // A limit of the data (a count above its stated bound): the reference's.
    let data = fo4_core::limit(300, 299, "record", 24).unwrap_err();
    assert_eq!(data.code, "LimitExceeded");
    assert!(reference_error(data, &scope).is_ok());
    let other = Error::new("Truncated", "record", 24, "range end <= 8", 12);
    assert!(reference_error(other, &scope).is_ok());
}

/// Loads the centre and its ring with every account under `root`; returns
/// the root's credits after absorbing, or the error.
fn absorb_with(f: &Fixture, root: &Budget) -> fo4_core::Result<u64> {
    let open = budget();
    let store = Store::open(&f.manifest, &open).unwrap();
    let vfs = fo4_vfs::Vfs::mount(&f.manifest, &open).unwrap();
    let mut loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, root);
    let mut scene = loader.cell(&key(0x810), root)?;
    let a = around(&store, &key(0x810), 2, root)?;
    absorb_around(&mut loader, &mut scene, &a, root)?;
    assert_eq!(scene.instances.len(), 7);
    Ok(root.used())
}

#[test]
fn each_cell_around_is_bounded_by_the_scope_limit_and_kept_by_the_root() {
    let f = fixture();
    // Without a scope limit: what the scene keeps.
    let kept = absorb_with(&f, &budget()).unwrap();
    // The smallest scope limit that loads every cell.
    let (mut lo, mut hi) = (0u64, kept);
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        let root = Budget::new(256 << 20).with_scope_limit(mid);
        match absorb_with(&f, &root) {
            Ok(_) => hi = mid,
            Err(e) => {
                assert_eq!(e.code, "LimitExceeded");
                lo = mid;
            }
        }
    }
    // One cell's work fits a scope well below the sum the scene keeps, and
    // the scene keeps the same credits as without the limit.
    assert!(hi < kept / 2, "scope {hi} of {kept}");
    let root = Budget::new(256 << 20).with_scope_limit(hi);
    assert_eq!(absorb_with(&f, &root).unwrap(), kept);
    let short = Budget::new(256 << 20).with_scope_limit(hi - 1);
    assert_eq!(absorb_with(&f, &short).unwrap_err().code, "LimitExceeded");
    // The root still bounds the sum, and says so.
    let small = Budget::new(kept - 1).with_scope_limit(hi).named("scene");
    let e = absorb_with(&f, &small).unwrap_err();
    assert!(e.expected.contains("(scene)"), "{e}");
}

#[test]
fn the_world_grid_agrees_with_the_search_around() {
    let f = fixture();
    let b = budget();
    let store = Store::open(&f.manifest, &b).unwrap();
    let g = world_grid(&store, &key(0x810), &b).unwrap();
    assert!(g.searched);
    assert_eq!(g.grid, Some([0, 0]));
    assert_eq!(g.cells_scanned, 6);
    assert_eq!(g.at([0, 0]), (Some(&key(0x810)), "cell"));
    assert_eq!(g.at([5, 5]), (Some(&key(0x870)), "cell"));
    assert_eq!(g.at([-1, 0]), (None, "ambiguous_grid"));
    assert_eq!(g.at([9, 9]), (None, "no_cell"));
    let a = around(&store, &key(0x810), MAX_RADIUS, &b).unwrap();
    for n in &a.neighbours {
        let (cell, outcome) = g.at(n.grid.unwrap());
        assert_eq!(
            (cell.cloned(), outcome),
            (n.cell.clone(), n.outcome),
            "{n:?}"
        );
    }
    let room = world_grid(&store, &key(0x8a0), &b).unwrap();
    assert!(!room.searched && room.cells.is_empty());
}

/// A row of four exterior cells, grid (0, 0) to (3, 0), two temporary
/// references each, and the world's persistent cell holding references
/// with the persistent flag (0x400) at squares (0, 0), (2, 0), (3, 0) and
/// (5, 0), the one at (3, 0) also initially disabled (0x800).
fn row_fixture() -> (TestDir, fo4_core::Manifest) {
    let side = SQUARE_SIZE as f32;
    let flagged = |id: u32, x: f32, flags: u32| {
        let mut r = sub(b"NAME", &0x801u32.to_le_bytes());
        let mut tr = Vec::new();
        for f in [x, 100.0, 0., 0., 0., 0.] {
            tr.extend(f.to_le_bytes());
        }
        r.extend(sub(b"DATA", &tr));
        record(b"REFR", id, flags, &r)
    };
    let mut persistent = record(b"CELL", 0x8b0, 0, &sub(b"EDID", b"Persistent\0"));
    let kids = [
        flagged(0x8b1, 0.5 * side, 0x400),
        flagged(0x8b2, 2.5 * side, 0x400),
        flagged(0x8b3, 3.5 * side, 0x400 | 0x800),
        flagged(0x8b4, 5.5 * side, 0x400),
    ]
    .concat();
    persistent.extend(group(6, 0x8b0, &group(8, 0x8b0, &kids)));
    let cells = [
        cell(0x810, 0, 0, 2),
        cell(0x820, 1, 0, 2),
        cell(0x830, 2, 0, 2),
        cell(0x840, 3, 0, 2),
    ]
    .concat();
    let mut children = persistent;
    children.extend(group(4, 0, &group(5, 0, &cells)));
    let world = [
        record(b"WRLD", 0x800, 0, &sub(b"EDID", b"World\0")),
        group(1, 0x800, &children),
    ]
    .concat();
    let mut body = group(
        0,
        u32::from_le_bytes(*b"STAT"),
        &record(b"STAT", 0x801, 0, &[]),
    );
    body.extend(group(0, u32::from_le_bytes(*b"WRLD"), &world));
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(0u32.to_le_bytes());
    hedr.extend(0x900u32.to_le_bytes());
    let mut plugin = record(b"TES4", 0, 1, &sub(b"HEDR", &hedr));
    plugin.extend(body);
    let temp = TestDir::new("scene-grid-row");
    let root = temp.join("Data");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("base.esm"), plugin).unwrap();
    let mut manifest = fixture().manifest;
    manifest.root = root;
    (temp, manifest)
}

/// The placed references a scene holds (drawn) and leaves disabled (the
/// run may enable them), as sorted ids.
fn held(scene: &Scene) -> (Vec<u32>, Vec<u32>) {
    let mut on: Vec<u32> = scene
        .instances
        .iter()
        .map(|i| i.reference.key.object_id)
        .collect();
    let mut off: Vec<u32> = scene.disabled.iter().map(|c| c.key.object_id).collect();
    on.sort_unstable();
    off.sort_unstable();
    (on, off)
}

/// Round 34 left this test undone: a follow grid walked across several
/// squares, recentring at each square the feet enter (one loader through
/// the whole walk, as a window keeps its records), holds at the end the
/// references a fresh load at the end square holds, temporary and
/// persistent, drawn and disabled. The window's drawing load and the play
/// mode's walking world choose them by one function (`absorb_about`), so
/// what is drawn and what can be solid come from the same set.
#[test]
fn a_recentred_follow_grid_holds_what_a_fresh_load_at_its_end_holds() {
    let (_temp, manifest) = row_fixture();
    let b = budget();
    let store = Store::open(&manifest, &b).unwrap();
    let vfs = fo4_vfs::Vfs::mount(&manifest, &b).unwrap();
    let cell_at = |sq: [i32; 2]| {
        store
            .cells()
            .find(|c| grid_of(&store, c, &b).ok().flatten() == Some(sq))
            .unwrap()
    };
    let mut loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, &b);
    let mut centre = None;
    let mut last = None;
    let mut recentres = 0;
    let mut x = 100.0;
    while x < 3.0 * SQUARE_SIZE + 2000.0 {
        let sq = square_of([x, 100.0, 0.0]);
        if centre != Some(sq) {
            centre = Some(sq);
            recentres += 1;
            let mut scene = loader.cell(&cell_at(sq), &b).unwrap();
            absorb_about(&mut loader, &mut scene, 1, true, &b).unwrap();
            last = Some(scene);
        }
        x += 300.0;
    }
    assert_eq!(recentres, 4);
    let walked = held(&last.unwrap());
    // A fresh load at the end square, with records read anew.
    let mut fresh_loader = Loader::new(&store, &vfs, "english", RuleLevel::Measured, &b);
    let mut fresh = fresh_loader.cell(&cell_at([3, 0]), &b).unwrap();
    let about = absorb_about(&mut fresh_loader, &mut fresh, 1, true, &b).unwrap();
    assert_eq!(walked, held(&fresh));
    // Squares (2, 0) and (3, 0) loaded, (1, 0) and (5, 0) not: the
    // temporaries of the two cells and the persistent reference standing
    // in (2, 0); the one in (3, 0) initially disabled.
    assert_eq!(
        walked,
        (vec![0x831, 0x832, 0x841, 0x842, 0x8b2], vec![0x8b3])
    );
    let j = about.persistent.unwrap();
    assert_eq!((j.added, j.disabled), (1, 1));
    // Without the persistent switch, only the temporaries.
    let mut plain = fresh_loader.cell(&cell_at([3, 0]), &b).unwrap();
    assert!(absorb_about(&mut fresh_loader, &mut plain, 1, false, &b)
        .unwrap()
        .persistent
        .is_none());
    assert_eq!(held(&plain), (vec![0x831, 0x832, 0x841, 0x842], vec![]));
}
