//! Songs come from anywhere, and what reads them is a lot of code by others. If that panics over a damaged file, then that
//! file can't be read; nothing else ends for it.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// What `go` makes, or None if it panics. What it has changed until then must not be used any more.
pub fn guarded<T>(go: impl FnOnce() -> T) -> Option<T> {
    let before = GUARDED.replace(true);
    let made = catch_unwind(AssertUnwindSafe(go)).ok();
    GUARDED.set(before);
    made
}

/// For the program's panic hook: this one is dealt with.
pub fn is_guarded() -> bool {
    GUARDED.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_that_ends() {
        assert_eq!((guarded(is_guarded), is_guarded()), (Some(true), false));
        let nothing: Vec<u8> = vec![];
        assert_eq!(guarded(|| guarded(|| nothing[nothing.len()]).is_none() && is_guarded()), Some(true));
        assert!(guarded(|| panic!("a damaged file")).is_none() && !is_guarded());
    }
}
