//! The project cache.
//!
//! Analysing a program (parsing every file, resolving every name) is the
//! costly part of nearly every request, and most requests arrive while
//! nothing has changed. A result is kept with the state of everything it was
//! computed from, each file's text by hash and the program's package list,
//! and used again while all of that is as it was. Open documents are read
//! from memory and other files from disk, so an edit in the editor, a save
//! from elsewhere and a `git checkout` all invalidate it the same way, with
//! no change notification needed. A change to one file recompiles its
//! program only; the programs of other root files stay cached.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Results kept (per kind): the most recently used programs. An editor has
/// a few programs open; a workspace search may visit many more.
const KEEP: usize = 8;

/// The state of a file that cannot be read.
pub const MISSING: u64 = u64::MAX;

pub fn hash_text(t: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

pub fn hash_of(v: &impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// What a cached result was computed from.
pub struct Deps {
    /// Every file read, by name, with the hash of its text.
    pub files: Vec<(String, u64)>,
    /// The program's packages and what could not be found.
    pub sig: u64,
}

struct Entry<T> {
    deps: Deps,
    value: Rc<T>,
    used: u64,
}

/// Results by the root file of their program.
pub struct Cache<T> {
    map: HashMap<String, Entry<T>>,
    clock: u64,
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Cache {
            map: HashMap::new(),
            clock: 0,
        }
    }
}

impl<T> Cache<T> {
    /// The result for `root`, if its dependencies are `valid`.
    pub fn get(&mut self, root: &str, valid: impl FnOnce(&Deps) -> bool) -> Option<Rc<T>> {
        self.clock += 1;
        let clock = self.clock;
        let e = self.map.get_mut(root)?;
        if !valid(&e.deps) {
            self.map.remove(root);
            return None;
        }
        e.used = clock;
        Some(e.value.clone())
    }

    /// Whether there is a result for `root` whose dependencies are `valid`.
    pub fn holds(&self, root: &str, valid: impl FnOnce(&Deps) -> bool) -> bool {
        self.map.get(root).is_some_and(|e| valid(&e.deps))
    }

    pub fn put(&mut self, root: String, deps: Deps, value: Rc<T>) {
        self.clock += 1;
        if self.map.len() >= KEEP
            && !self.map.contains_key(&root)
            && let Some(old) = self
                .map
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone())
        {
            self.map.remove(&old);
        }
        self.map.insert(
            root,
            Entry {
                deps,
                value,
                used: self.clock,
            },
        );
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deps(h: u64) -> Deps {
        Deps {
            files: vec![("a".into(), h)],
            sig: 0,
        }
    }

    #[test]
    fn a_result_lives_while_its_files_are_unchanged() {
        let mut c: Cache<u32> = Cache::default();
        c.put("r".into(), deps(1), Rc::new(7));
        assert_eq!(c.get("r", |d| d.files[0].1 == 1).as_deref(), Some(&7));
        assert!(c.get("r", |d| d.files[0].1 == 2).is_none());
        assert!(c.is_empty(), "a stale result is dropped");
    }

    #[test]
    fn the_least_recently_used_program_goes_first() {
        let mut c: Cache<u32> = Cache::default();
        for i in 0..KEEP {
            c.put(format!("r{i}"), deps(0), Rc::new(0));
        }
        // Using r0 makes r1 the oldest.
        assert!(c.get("r0", |_| true).is_some());
        c.put("new".into(), deps(0), Rc::new(0));
        assert_eq!(c.len(), KEEP);
        assert!(c.get("r1", |_| true).is_none());
        assert!(c.get("r0", |_| true).is_some());
    }
}
