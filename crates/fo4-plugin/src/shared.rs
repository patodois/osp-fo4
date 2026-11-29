//! One store of records and one archive index per manifest, opened once and
//! shared read-only between the threads that read records (`Arc`): the
//! run's, the walker's build-ahead thread, the way's search and the window's
//! data thread each used to open their own (about 0.86 GB each with the
//! archive index). The registry keeps only a weak handle: the store and the
//! index are dropped when the last holder lets go, and the next ask opens
//! them again. A viewer and play policy, not a claim about the game.
use crate::typed::Store;
use fo4_core::{Budget, Manifest, Result};
use std::sync::{Arc, Mutex, Weak};

/// A manifest's records and mounted archives, opened as the play threads
/// open them (the store under the manifest's override memory, the index
/// under its VFS memory). Cloning it clones the handles.
#[derive(Clone)]
pub struct Opened {
    pub manifest: Manifest,
    pub store: Arc<Store>,
    pub vfs: Arc<fo4_vfs::Vfs>,
}

/// The registry: the key of each opened manifest and weak handles to what
/// it opened.
type Registry = Vec<(String, Weak<Store>, Weak<fo4_vfs::Vfs>)>;
static OPENED: Mutex<Registry> = Mutex::new(Vec::new());

/// What makes two manifests open the same files: the whole manifest with its
/// root made canonical when it can be (the window gives the data folder
/// apart, the run the manifest's own root).
pub fn key(m: &Manifest) -> String {
    let mut m = m.clone();
    if let Ok(root) = m.root.canonicalize() {
        m.root = root;
    }
    format!("{m:?}")
}

/// The opened store and index of `m`: the ones another thread holds, else
/// opened now (one thread opens; another asking meanwhile waits and takes
/// the same). What only one of them is still held for is reused, the other
/// opened again.
pub fn open(m: &Manifest) -> Result<Opened> {
    let k = key(m);
    let mut reg = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    reg.retain(|(_, s, v)| s.strong_count() > 0 || v.strong_count() > 0);
    let held = reg.iter().position(|(key, _, _)| *key == k);
    let (store, vfs) = match held {
        Some(i) => (reg[i].1.upgrade(), reg[i].2.upgrade()),
        None => (None, None),
    };
    let vfs = match vfs {
        Some(v) => v,
        None => Arc::new(fo4_vfs::Vfs::mount(
            m,
            &Budget::new(m.limits.max_vfs_memory),
        )?),
    };
    let store = match store {
        Some(s) => s,
        None => Arc::new(Store::open(m, &Budget::new(m.limits.max_override_memory))?),
    };
    let entry = (k, Arc::downgrade(&store), Arc::downgrade(&vfs));
    match held {
        Some(i) => reg[i] = entry,
        None => reg.push(entry),
    }
    Ok(Opened {
        manifest: m.clone(),
        store,
        vfs,
    })
}

/// How many manifests have a store or an index held somewhere now.
pub fn held() -> usize {
    OPENED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(_, s, v)| s.strong_count() > 0 || v.strong_count() > 0)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_shareable<T: Send + Sync>() {}

    #[test]
    fn the_store_and_the_index_can_be_shared_between_threads() {
        assert_shareable::<Store>();
        assert_shareable::<fo4_vfs::Vfs>();
        assert_shareable::<Opened>();
        assert_shareable::<Budget>();
    }
}
