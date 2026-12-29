//! Asynchronous tasks.

pub mod coop;
#[cfg(feature = "rt")]
mod error;
#[cfg(feature = "rt")]
mod join;
#[cfg(feature = "rt")]
mod join_set;
#[cfg(feature = "rt")]
mod spawn;
#[cfg(feature = "rt")]
#[rustfmt::skip]
mod task_local;

#[cfg(feature = "rt")]
pub use {
    coop::{consume_budget, unconstrained},
    error::JoinError,
    join::{AbortHandle, Id, JoinHandle},
    join_set::JoinSet,
    spawn::{LocalSet, block_in_place, spawn, spawn_blocking, spawn_local, yield_now},
    task_local::LocalKey,
};

/// The futures of this module.
#[cfg(feature = "rt")]
pub mod futures {
    pub use super::task_local::TaskLocalFuture;
}

/// The output of a task whose panic or cancellation is an error of the operation it did.
#[cfg(feature = "net")]
pub(crate) fn output_of<T>(result: Result<std::io::Result<T>, crate::backend::TaskError>) -> std::io::Result<T> {
    result.unwrap_or_else(|error| Err(into_io(error)))
}

#[cfg(any(feature = "rt", feature = "net"))]
fn into_io(error: crate::backend::TaskError) -> std::io::Error {
    use crate::backend::TaskError;
    std::io::Error::other(match error {
        TaskError::Cancelled(None) => "task was cancelled".to_owned(),
        // Not with the kind of the reason: that is `WouldBlock` for a thread, and means "wait" to whoever reads or writes.
        TaskError::Cancelled(Some(error)) => format!("task was cancelled, as there is no thread for it: {error}"),
        TaskError::Panicked(_) => "task panicked".to_owned(),
    })
}
