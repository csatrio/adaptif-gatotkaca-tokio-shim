//! The semaphore as tokio's locks know it: with permits by number, and without a guard for them.

#![forbid(unsafe_code)]

use super::semaphore::Take;
pub(crate) use super::semaphore::TryAcquireError;

#[derive(Debug)]
pub(crate) struct Semaphore(super::Semaphore);

impl Semaphore {
    pub(crate) fn new(permits: usize) -> Self {
        Self(super::Semaphore::new(permits))
    }

    pub(crate) const fn const_new(permits: usize) -> Self {
        Self(super::Semaphore::const_new(permits))
    }

    pub(crate) fn acquire(&self, permits: usize) -> Take<'_> {
        self.0.take(permits)
    }

    pub(crate) fn try_acquire(&self, permits: usize) -> Result<(), TryAcquireError> {
        self.0.try_take(permits)
    }

    pub(crate) fn release(&self, permits: usize) {
        self.0.add_permits(permits);
    }
}
