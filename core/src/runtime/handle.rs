//! The handle to a runtime.

use std::fmt;
use std::marker::PhantomData;

use super::RuntimeFlavor;
use crate::backend::HandleImpl;
use crate::task::JoinHandle;

/// A handle to a runtime: spawns work on it from any thread.
#[derive(Clone)]
pub struct Handle<B>(B);

impl<B: HandleImpl> Handle<B> {
    pub(super) fn new(backend: B) -> Self {
        Self(backend)
    }

    pub(super) fn backend(&self) -> &B {
        &self.0
    }

    /// The runtime of this thread.
    ///
    /// # Panics
    ///
    /// Panics if there is none.
    #[track_caller]
    pub fn current() -> Self {
        Self(crate::current())
    }

    /// The runtime of this thread.
    ///
    /// # Errors
    ///
    /// If there is none.
    pub fn try_current() -> Result<Self, TryCurrentError> {
        B::try_current().map(Self).ok_or(TryCurrentError(()))
    }

    /// Makes this the runtime of the thread until the guard is dropped.
    pub fn enter(&self) -> EnterGuard<'_, B> {
        EnterGuard { _guard: self.0.enter(), _handle: PhantomData }
    }

    /// Blocks this thread until `future` completes.
    ///
    /// # Panics
    ///
    /// Panics on a worker of a runtime.
    #[track_caller]
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.0.block_on(future)
    }

    /// Runs `future` as a task.
    pub fn spawn<F>(&self, future: F) -> JoinHandle<B, F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        JoinHandle::new(self.0.spawn(future))
    }

    /// Runs `func`, which may block, on the blocking pool.
    pub fn spawn_blocking<F, R>(&self, func: F) -> JoinHandle<B, R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        JoinHandle::new(self.0.spawn_blocking(func))
    }

    /// For `blocking!`.
    #[doc(hidden)]
    pub fn spawn_detached(&self, work: Box<dyn FnOnce() + Send>, mandatory: bool) {
        if mandatory {
            self.0.spawn_mandatory_blocking(work);
        } else {
            drop(self.0.spawn_blocking(work));
        }
    }

    /// Where the runtime polls its tasks.
    pub fn runtime_flavor(&self) -> RuntimeFlavor {
        if self.0.is_current_thread() { RuntimeFlavor::CurrentThread } else { RuntimeFlavor::MultiThread }
    }

    /// Which runtime of the process it is.
    pub fn id(&self) -> Id {
        Id(self.0.runtime_id())
    }

    /// A few numbers about the runtime.
    pub fn metrics(&self) -> RuntimeMetrics<B> {
        RuntimeMetrics(self.0.clone())
    }
}

impl<B: fmt::Debug> fmt::Debug for Handle<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Puts the runtime back that was the thread's before.
#[derive(Debug)]
#[must_use = "Creating and dropping a guard does nothing"]
pub struct EnterGuard<'a, B: HandleImpl> {
    _guard: B::EnterGuard,
    _handle: PhantomData<&'a Handle<B>>,
}

/// Which runtime of the process.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct Id(u64);

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The thread has no runtime.
#[derive(Debug)]
pub struct TryCurrentError(());

impl fmt::Display for TryCurrentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(crate::NO_RUNTIME)
    }
}

impl std::error::Error for TryCurrentError {}

/// Numbers about a runtime.
#[derive(Debug, Clone)]
pub struct RuntimeMetrics<B>(B);

impl<B: HandleImpl> RuntimeMetrics<B> {
    /// How many workers there are.
    pub fn num_workers(&self) -> usize {
        self.0.worker_count()
    }

    /// Tasks and blocking calls that have not ended.
    pub fn num_alive_tasks(&self) -> usize {
        self.0.live_tasks()
    }
}
