//! Programs open in the editor that read a file which is not theirs: a
//! package beside the program that uses it, both open. A change to the
//! package changes what is wrong in the program, so the program is checked
//! again too, after the debounce.

use crate::server::{Server, is_overpy, name_of_uri};
use std::io::Write;
use std::path::Path;

impl<W: Write> Server<W> {
    /// Asks for the diagnostics of every other open program that read the
    /// file of `uri` when it was last checked.
    pub(crate) fn schedule_dependents(&mut self, uri: &str) {
        let name = name_of_uri(uri);
        let own = self.root_of(&name);
        let roots: Vec<String> = (self.published.iter())
            .filter(|(root, _)| **root != own && !is_overpy(root))
            .filter(|(_, files)| files.iter().any(|u| name_of_uri(u) == name))
            .map(|(root, _)| root.clone())
            .collect();
        for root in roots {
            self.schedule_root(&root);
        }
    }

    /// Asks for the diagnostics of every open program whose files or
    /// packages are not as they were when it was last checked.
    pub(crate) fn schedule_outdated(&mut self) {
        let mut roots: Vec<String> = self.docs.keys().map(|k| self.root_of(k)).collect();
        roots.sort_unstable();
        roots.dedup();
        for root in roots {
            if !is_overpy(&root) && !self.is_checked(&root) {
                self.schedule_root(&root);
            }
        }
    }

    /// Schedules the program of `root` through one of its open documents.
    fn schedule_root(&mut self, root: &str) {
        let open = (self.docs.iter())
            .filter(|(name, _)| self.root_of(name) == root)
            .map(|(_, d)| d.uri.clone())
            .min();
        if let Some(uri) = open {
            self.schedule(&uri);
        }
    }

    /// Whether `file`, read by the program of `root`, is a package's file
    /// that is open itself: its own check says what is wrong in it. The
    /// `mod` files of a program lie in its own folder.
    pub(crate) fn speaks_for_itself(&self, file: &str, root: &str) -> bool {
        self.docs.contains_key(file)
            && Path::new(file).parent() != Path::new(root).parent()
            && self.root_of(file) != root
    }
}
