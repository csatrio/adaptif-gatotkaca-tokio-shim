//! Channels, [`Notify`] and [`Semaphore`], as tokio's behave. Written here on std's locks, without unsafe code: tokio links its waiters
//! through the waiting futures themselves, these are kept in a map by number.
//!
//! No waker is called, and no value of the caller's is dropped, while a lock is held.

#![forbid(unsafe_code)]

pub mod mpsc;
mod notify;
pub mod oneshot;
mod semaphore;
pub mod watch;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::task::Waker;

pub use notify::Notify;
pub use semaphore::{AcquireError, OwnedSemaphorePermit, Semaphore, TryAcquireError};

/// Named future types.
pub mod futures {
    pub use super::notify::Notified;
}

/// Wakes them all. One that panics does not keep the others waiting; tokio forgets those behind it. The panic hook has told of it.
fn wake_all(wakers: impl IntoIterator<Item = Waker>) {
    for waker in wakers {
        let _ = catch_unwind(AssertUnwindSafe(|| waker.wake()));
    }
}
