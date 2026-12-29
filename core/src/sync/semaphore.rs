//! A number of permits, handed out in the order they are asked for.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker, ready};

use super::wake_all;
use crate::loom::sync::Mutex;
use crate::task::coop::poll_proceed;

/// Hands out permits, first come first served: a large request at the front keeps smaller ones behind it waiting.
pub struct Semaphore(Mutex<State>);

struct State {
    permits: usize,
    closed: bool,
    next_id: u64,
    /// Who waits, the oldest first.
    waiting: BTreeMap<u64, Waiter>,
    /// Who got the permits and does not know yet.
    granted: BTreeSet<u64>,
}

struct Waiter {
    wants: usize,
    waker: Waker,
}

impl State {
    /// Serves from the front as far as the permits reach.
    fn grant(&mut self) -> Vec<Waker> {
        let mut wakers = Vec::new();
        while let Some(first) = self.waiting.first_entry()
            && first.get().wants <= self.permits
        {
            self.permits -= first.get().wants;
            let (id, waiter) = first.remove_entry();
            self.granted.insert(id);
            wakers.push(waiter.waker);
        }
        wakers
    }

    fn try_take(&mut self, wants: usize) -> Result<(), TryAcquireError> {
        if self.closed {
            Err(TryAcquireError::Closed)
        } else if self.free() < wants {
            Err(TryAcquireError::NoPermits)
        } else {
            self.permits -= wants;
            Ok(())
        }
    }

    /// Permits that nobody waits for: what is there while somebody waits is kept for the first of them.
    fn free(&self) -> usize {
        if self.waiting.is_empty() { self.permits } else { 0 }
    }
}

impl Semaphore {
    /// The most permits there can be.
    pub const MAX_PERMITS: usize = usize::MAX >> 3;

    /// # Panics
    ///
    /// Panics if there are more than [`MAX_PERMITS`](Self::MAX_PERMITS).
    #[track_caller]
    pub fn new(permits: usize) -> Self {
        assert!(permits <= Self::MAX_PERMITS, "a semaphore may not have more than MAX_PERMITS permits ({})", Self::MAX_PERMITS);
        Self::with(permits, false)
    }

    /// As [`new`](Self::new), for a `static`.
    #[track_caller]
    pub const fn const_new(permits: usize) -> Self {
        assert!(permits <= Self::MAX_PERMITS, "a semaphore may not have more than MAX_PERMITS permits");
        Self::with(permits, false)
    }

    pub(super) fn new_closed() -> Self {
        Self::const_new_closed()
    }

    pub(super) const fn const_new_closed() -> Self {
        Self::with(0, true)
    }

    const fn with(permits: usize, closed: bool) -> Self {
        Self(Mutex::new(State { permits, closed, next_id: 0, waiting: BTreeMap::new(), granted: BTreeSet::new() }))
    }

    /// Permits that can be had now.
    pub fn available_permits(&self) -> usize {
        self.0.lock().free()
    }

    /// Adds `n` permits.
    ///
    /// # Panics
    ///
    /// Panics if there would be more than [`MAX_PERMITS`](Self::MAX_PERMITS).
    pub fn add_permits(&self, n: usize) {
        let mut state = self.0.lock();
        let permits = state.permits.checked_add(n).filter(|permits| *permits <= Self::MAX_PERMITS);
        let Some(permits) = permits else {
            drop(state);
            panic!("number of added permits ({n}) would overflow MAX_PERMITS ({})", Self::MAX_PERMITS);
        };
        state.permits = permits;
        let wakers = state.grant();
        drop(state);
        wake_all(wakers);
    }

    /// Takes up to `n` permits away for good, and tells how many it took.
    pub fn forget_permits(&self, n: usize) -> usize {
        let mut state = self.0.lock();
        let taken = n.min(state.free());
        state.permits -= taken;
        taken
    }

    /// Refuses every request from now on, those that wait included.
    pub fn close(&self) {
        let mut state = self.0.lock();
        state.closed = true;
        let waiting = std::mem::take(&mut state.waiting);
        drop(state);
        wake_all(waiting.into_values().map(|waiter| waiter.waker));
    }

    /// Whether [`close`](Self::close) was called.
    pub fn is_closed(&self) -> bool {
        self.0.lock().closed
    }

    /// Waits for one permit.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed.
    pub async fn acquire(&self) -> Result<SemaphorePermit<'_>, AcquireError> {
        self.acquire_many(1).await
    }

    /// Waits for `n` permits at once.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed.
    pub async fn acquire_many(&self, n: u32) -> Result<SemaphorePermit<'_>, AcquireError> {
        self.take(n as usize).await?;
        Ok(SemaphorePermit { semaphore: self, permits: n as usize })
    }

    /// Takes one permit if it can be had now.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed or has none.
    pub fn try_acquire(&self) -> Result<SemaphorePermit<'_>, TryAcquireError> {
        self.try_acquire_many(1)
    }

    /// Takes `n` permits if they can be had now.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed or has too few.
    pub fn try_acquire_many(&self, n: u32) -> Result<SemaphorePermit<'_>, TryAcquireError> {
        self.try_take(n as usize)?;
        Ok(SemaphorePermit { semaphore: self, permits: n as usize })
    }

    /// Waits for one permit.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed.
    pub async fn acquire_owned(self: Arc<Self>) -> Result<OwnedSemaphorePermit, AcquireError> {
        self.acquire_many_owned(1).await
    }

    /// Waits for `n` permits at once.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed.
    pub async fn acquire_many_owned(self: Arc<Self>, n: u32) -> Result<OwnedSemaphorePermit, AcquireError> {
        self.take(n as usize).await?;
        Ok(OwnedSemaphorePermit { semaphore: self, permits: n as usize })
    }

    /// Takes one permit if it can be had now.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed or has none.
    pub fn try_acquire_owned(self: Arc<Self>) -> Result<OwnedSemaphorePermit, TryAcquireError> {
        self.try_acquire_many_owned(1)
    }

    /// Takes `n` permits if they can be had now.
    ///
    /// # Errors
    ///
    /// If the semaphore is closed or has too few.
    pub fn try_acquire_many_owned(self: Arc<Self>, n: u32) -> Result<OwnedSemaphorePermit, TryAcquireError> {
        self.try_take(n as usize)?;
        Ok(OwnedSemaphorePermit { semaphore: self, permits: n as usize })
    }

    /// Waits for permits, for good: whoever takes them adds them again.
    pub(super) fn take(&self, wants: usize) -> Take<'_> {
        Take { semaphore: self, wants, place: Place::New }
    }

    pub(super) fn try_take(&self, wants: usize) -> Result<(), TryAcquireError> {
        self.0.lock().try_take(wants)
    }

    /// Every permit that is not taken, whether or not somebody waits for it.
    pub(super) fn idle_permits(&self) -> usize {
        self.0.lock().permits
    }
}

impl fmt::Debug for Semaphore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Semaphore").field("permits", &self.available_permits()).field("closed", &self.is_closed()).finish_non_exhaustive()
    }
}

/// Takes permits. Dropped after it was granted them and before it knew, it gives them back.
pub(crate) struct Take<'a> {
    semaphore: &'a Semaphore,
    wants: usize,
    place: Place,
}

enum Place {
    New,
    Waiting(u64),
    /// It has the permits, and had no budget to say so.
    Taken,
    Done,
}

impl Future for Take<'_> {
    type Output = Result<(), AcquireError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        {
            let mut state = this.semaphore.0.lock();
            match this.place {
                Place::Done => panic!("polled after completion"),
                // First, as in tokio: who got its permits and did not know yet is refused, too. Else a value is sent to a receiver that is gone.
                _ if state.closed => {
                    let has_permits = match this.place {
                        Place::Taken => true,
                        Place::Waiting(id) => state.granted.remove(&id),
                        Place::New | Place::Done => false,
                    };
                    if has_permits {
                        // Nobody waits for them any more.
                        state.permits += this.wants;
                    }
                    this.place = Place::Done;
                    return Poll::Ready(Err(AcquireError(())));
                }
                Place::Taken => {}
                Place::Waiting(id) if state.granted.remove(&id) => {}
                Place::Waiting(id) => {
                    let old = state.waiting.insert(id, Waiter { wants: this.wants, waker: cx.waker().clone() });
                    drop(state);
                    drop(old);
                    return Poll::Pending;
                }
                Place::New if state.try_take(this.wants).is_ok() => {}
                Place::New => {
                    state.next_id += 1;
                    let id = state.next_id;
                    state.waiting.insert(id, Waiter { wants: this.wants, waker: cx.waker().clone() });
                    this.place = Place::Waiting(id);
                    return Poll::Pending;
                }
            }
            this.place = Place::Taken;
        }
        // Only now: without a budget it has taken its place in the queue all the same, and nobody overtakes it.
        ready!(poll_proceed(cx)).made_progress();
        this.place = Place::Done;
        Poll::Ready(Ok(()))
    }
}

impl Drop for Take<'_> {
    fn drop(&mut self) {
        let id = match self.place {
            Place::Waiting(id) => id,
            Place::Taken => return self.semaphore.add_permits(self.wants),
            Place::New | Place::Done => return,
        };
        let mut state = self.semaphore.0.lock();
        if state.granted.remove(&id) {
            state.permits += self.wants;
        }
        let own = state.waiting.remove(&id);
        // The next in line may want less.
        let wakers = state.grant();
        drop(state);
        wake_all(wakers);
        // Last: its destructor may panic.
        drop(own);
    }
}

/// Both kinds of permits have the same calls.
macro_rules! permit {
    ($(#[$doc:meta])* $name:ident $(<$life:lifetime>)?, $semaphore:ty) => {
        $(#[$doc])*
        #[must_use]
        #[derive(Debug)]
        pub struct $name $(<$life>)? {
            semaphore: $semaphore,
            permits: usize,
        }

        impl $(<$life>)? $name $(<$life>)? {
            /// Never gives the permits back.
            pub fn forget(mut self) {
                self.permits = 0;
            }

            /// Takes the permits of `other` over.
            ///
            /// # Panics
            ///
            /// Panics if they are of another semaphore.
            #[track_caller]
            pub fn merge(&mut self, mut other: Self) {
                assert!(std::ptr::eq(&raw const *self.semaphore, &raw const *other.semaphore), "merging permits from different semaphore instances");
                self.permits += std::mem::take(&mut other.permits);
            }

            /// Gives `n` of its permits to a new one, `None` if it has fewer.
            pub fn split(&mut self, n: usize) -> Option<Self> {
                self.permits = self.permits.checked_sub(n)?;
                Some(Self { semaphore: self.semaphore.clone(), permits: n })
            }

            /// How many permits it holds.
            pub fn num_permits(&self) -> usize {
                self.permits
            }
        }

        impl $(<$life>)? Drop for $name $(<$life>)? {
            fn drop(&mut self) {
                if self.permits > 0 {
                    self.semaphore.add_permits(self.permits);
                }
            }
        }
    };
}
permit!(
    /// Permits of a semaphore, given back when dropped.
    SemaphorePermit<'a>,
    &'a Semaphore
);
permit!(
    /// Permits of a semaphore, given back when dropped.
    OwnedSemaphorePermit,
    Arc<Semaphore>
);

impl<'a> SemaphorePermit<'a> {
    /// The semaphore they are of.
    pub fn semaphore(&self) -> &'a Semaphore {
        self.semaphore
    }
}

impl OwnedSemaphorePermit {
    /// The semaphore they are of.
    pub fn semaphore(&self) -> &Arc<Semaphore> {
        &self.semaphore
    }
}

/// The semaphore is closed.
#[derive(Debug)]
pub struct AcquireError(());

impl fmt::Display for AcquireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("semaphore closed")
    }
}

impl std::error::Error for AcquireError {}

/// Why permits could not be taken at once.
#[derive(Debug, PartialEq, Eq)]
pub enum TryAcquireError {
    /// The semaphore is closed.
    Closed,
    /// It has too few.
    NoPermits,
}

impl fmt::Display for TryAcquireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Closed => "semaphore closed",
            Self::NoPermits => "no permits available",
        })
    }
}

impl std::error::Error for TryAcquireError {}
