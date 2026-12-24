//! For the pastes that read the game: the options they are compiled with.

use overrust_compiler::Options;
use overrust_compiler::passes::Passes;

/// The default options with the numbers kept. A paste that measures what the
/// game does stays the text that was, or will be, read there, and shows its
/// own values as written: `short-numbers` would put a `False` in a `Vector`
/// whose reading is about its 0.
pub fn keeping_numbers() -> Options {
    Options {
        passes: Passes::default().without("short-numbers"),
        ..Options::default()
    }
}
