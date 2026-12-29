//! Small things that tokio's files use.

#![allow(dead_code, reason = "depends on the features")]

#[rustfmt::skip]
pub(crate) mod error;
#[cfg(feature = "sync")]
#[allow(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc, clippy::unwrap_used, reason = "tokio's file")]
#[rustfmt::skip]
pub(crate) mod linked_list;
#[cfg(feature = "sync")]
#[allow(clippy::undocumented_unsafe_blocks, reason = "tokio's file")]
#[rustfmt::skip]
mod wake_list;
#[cfg(feature = "sync")]
pub(crate) use wake_list::WakeList;
#[cfg(all(feature = "fs", not(test)))]
#[allow(clippy::undocumented_unsafe_blocks, reason = "tokio's file")]
#[rustfmt::skip]
pub(crate) mod as_ref;
#[cfg(all(feature = "fs", not(test)))]
#[allow(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc, reason = "tokio's file")]
#[rustfmt::skip]
mod typeid;

pub(crate) mod memchr {
    pub(crate) fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
        haystack.iter().position(|byte| *byte == needle)
    }
}

/// tokio's tracing, which is not here.
pub(crate) mod trace {
    use std::panic::Location;

    pub(crate) fn caller_location() -> Option<&'static Location<'static>> {
        None
    }
}

/// A number below `n`, for `select!` to start with. Not for secrets.
#[cfg(any(feature = "macros", feature = "sync"))]
pub(crate) fn thread_rng_n(n: u32) -> u32 {
    use std::cell::Cell;
    use std::hash::{BuildHasher, RandomState};

    thread_local! {
        /// `None` until its first use.
        static STATE: Cell<Option<u64>> = const { Cell::new(None) };
    }

    // splitmix64: any seed does, zero included.
    let state = STATE.get().unwrap_or_else(|| RandomState::new().hash_one(0)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    STATE.set(Some(state));
    let mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let random = (mixed ^ (mixed >> 31)) >> 32;
    // The upper half of the product of two numbers below 2^32, one of them `n`.
    ((random * u64::from(n)) >> 32) as u32
}
