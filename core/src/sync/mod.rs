//! Channels and locks. [`Mutex`], [`RwLock`], [`OnceCell`], [`broadcast`] and [`watch`] are tokio's own code, over the [`Notify`] and [`Semaphore`] here.
//!
//! Those two, [`mpsc`] and [`oneshot`] behave as tokio's, and are written here on std's locks, without unsafe code: tokio links its waiters
//! through the waiting futures themselves, these are kept in a map by number.
//!
//! No waker is called, and no value of the caller's is dropped, while a lock is held.

mod batch_semaphore;
#[allow(clippy::undocumented_unsafe_blocks, clippy::unwrap_used, clippy::expect_used, missing_docs, reason = "tokio's file")]
#[rustfmt::skip]
pub mod broadcast;
pub mod mpsc;
#[allow(clippy::undocumented_unsafe_blocks, missing_docs, reason = "tokio's file")]
#[rustfmt::skip]
mod mutex;
mod notify;
#[allow(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc, missing_docs, reason = "tokio's file")]
#[rustfmt::skip]
mod once_cell;
pub mod oneshot;
#[allow(clippy::undocumented_unsafe_blocks, missing_docs, reason = "tokio's file")]
#[rustfmt::skip]
mod rwlock;
mod semaphore;
#[allow(clippy::undocumented_unsafe_blocks, clippy::unwrap_used, clippy::expect_used, missing_docs, reason = "tokio's file")]
#[rustfmt::skip]
pub mod watch;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::task::Waker;

pub use mutex::{MappedMutexGuard, Mutex, MutexGuard, OwnedMappedMutexGuard, OwnedMutexGuard, TryLockError};
pub use notify::Notify;
pub use once_cell::{OnceCell, SetError};
pub use rwlock::{
    RwLock, owned_read_guard::OwnedRwLockReadGuard, owned_write_guard::OwnedRwLockWriteGuard,
    owned_write_guard_mapped::OwnedRwLockMappedWriteGuard, read_guard::RwLockReadGuard, write_guard::RwLockWriteGuard,
    write_guard_mapped::RwLockMappedWriteGuard,
};
pub use semaphore::{AcquireError, OwnedSemaphorePermit, Semaphore, SemaphorePermit, TryAcquireError};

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
