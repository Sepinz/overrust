//! Scoped threads joined so that a panic on one is not lost.

/// What the scoped thread `h` returned; a panic on it is raised again here,
/// with its own payload: a simulation that panicked is never taken for one
/// that ran.
pub(crate) fn joined<T>(h: std::thread::ScopedJoinHandle<'_, T>) -> T {
    h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload of the panic `f` raised, if it raised one.
    fn payload(f: impl FnOnce()) -> Option<String> {
        let e = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).err()?;
        let text = (e.downcast_ref::<&str>().map(|s| s.to_string()))
            .or_else(|| e.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Some(text)
    }

    #[test]
    fn a_panic_on_a_scoped_thread_is_raised_again_with_its_payload() {
        let got = payload(|| {
            std::thread::scope(|sc| {
                let h = sc.spawn(|| -> u32 { std::panic::panic_any("the run panicked") });
                joined(h)
            });
        });
        assert_eq!(got.as_deref(), Some("the run panicked"));
    }
}
