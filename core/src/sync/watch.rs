//! A value that one end replaces and the other ends look at. Only the last value is kept.

use std::error::Error;
use std::fmt;
use std::future::poll_fn;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use super::Notify;
use crate::task::coop::poll_proceed;

#[derive(Debug)]
struct Shared<T> {
    value: RwLock<T>,
    /// How many values were sent.
    version: AtomicU64,
    /// The sender is gone. Set after its last value.
    closed: AtomicBool,
    /// Told of each new value, and of the end.
    changed: Notify,
}

impl<T> Shared<T> {
    fn read(&self) -> Ref<'_, T> {
        Ref(self.value.read().unwrap_or_else(PoisonError::into_inner))
    }
}

/// A channel that holds `init` until another value is sent.
pub fn channel<T>(init: T) -> (Sender<T>, Receiver<T>) {
    let shared =
        Arc::new(Shared { value: RwLock::new(init), version: AtomicU64::new(0), closed: AtomicBool::new(false), changed: Notify::new() });
    (Sender(shared.clone()), Receiver { shared, seen: 0 })
}

/// Replaces the value. Dropping it closes the channel, whose last value can still be seen.
#[derive(Debug)]
pub struct Sender<T>(Arc<Shared<T>>);

impl<T> Sender<T> {
    /// Replaces the value, also when nobody looks, and returns the one before. Blocks while a [`Ref`] is held.
    pub fn send_replace(&self, value: T) -> T {
        let mut current = self.0.value.write().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *current, value);
        self.0.version.fetch_add(1, SeqCst);
        drop(current);
        self.0.changed.notify_waiters();
        before
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.0.closed.store(true, SeqCst);
        self.0.changed.notify_waiters();
    }
}

/// Looks at the value.
#[derive(Debug)]
pub struct Receiver<T> {
    shared: Arc<Shared<T>>,
    /// The version it has seen.
    seen: u64,
}

impl<T> Clone for Receiver<T> {
    fn clone(&self) -> Self {
        Self { shared: self.shared.clone(), seen: self.seen }
    }
}

impl<T> Receiver<T> {
    /// The value now. The sender waits, and blocks its thread, until the result is dropped.
    pub fn borrow(&self) -> Ref<'_, T> {
        self.shared.read()
    }

    /// Waits for a value that this receiver has not waited for yet. Those sent meanwhile count as one. [`borrow`](Self::borrow) marks none
    /// as seen.
    ///
    /// # Errors
    ///
    /// If the sender is gone and its last value was seen.
    pub async fn changed(&mut self) -> Result<(), error::RecvError> {
        poll_fn(|cx| poll_proceed(cx).map(|coop| coop.made_progress())).await;
        loop {
            // Before the look at the version: what is sent after it ends this wait.
            let changed = self.shared.changed.notified();
            // Also before, since the sender goes after its last value.
            let closed = self.shared.closed.load(SeqCst);
            let version = self.shared.version.load(SeqCst);
            if version != self.seen {
                self.seen = version;
                return Ok(());
            }
            if closed {
                return Err(error::RecvError(()));
            }
            changed.await;
        }
    }
}

/// The value, locked against the sender.
#[derive(Debug)]
pub struct Ref<'a, T>(RwLockReadGuard<'a, T>);

impl<T> Deref for Ref<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// What can go wrong.
pub mod error {
    use super::{Error, fmt};

    /// The sender is gone.
    #[derive(Debug, Clone)]
    pub struct RecvError(pub(super) ());

    impl fmt::Display for RecvError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("channel closed")
        }
    }

    impl Error for RecvError {}
}
