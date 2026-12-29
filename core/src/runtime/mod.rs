//! The runtime: the backend's, under tokio's names.

#![forbid(unsafe_code)]

mod builder;
mod handle;

use std::cell::RefCell;
use std::fmt;
use std::io;
use std::marker::PhantomData;
use std::time::Duration;

use crate::backend::{HandleImpl, RuntimeImpl};
use crate::task::JoinHandle;

pub use builder::Builder;
pub use handle::{EnterGuard, Handle, Id, RuntimeMetrics, TryCurrentError};

/// Where a runtime polls its tasks.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RuntimeFlavor {
    /// On the thread that is in `block_on`.
    CurrentThread,
    /// On a pool.
    MultiThread,
}

/// The index of the worker this thread is, `None` outside a runtime.
pub fn worker_index<B: HandleImpl>() -> Option<usize> {
    let handle = B::try_current()?;
    // The thread that runs a current-thread runtime is its one worker, also between two tasks.
    handle.current_worker().or_else(|| handle.is_driven_here().then_some(0))
}

/// A runtime. Dropping it cancels its tasks and waits until the polls and blocking calls that were running have returned.
pub struct Runtime<B: HandleImpl> {
    /// `None` once a shutdown consumed it.
    backend: Option<B::Runtime>,
    handle: Handle<B>,
}

impl<B: HandleImpl> Runtime<B> {
    fn from_backend(backend: B::Runtime) -> Self {
        Self { handle: Handle::new(backend.handle()), backend: Some(backend) }
    }

    /// A runtime with a worker for each CPU.
    ///
    /// # Errors
    ///
    /// The system's error if it refuses a thread.
    #[cfg(feature = "rt-multi-thread")]
    pub fn new() -> io::Result<Self> {
        Builder::new_multi_thread().enable_all().build()
    }

    /// A handle that spawns work here from any thread.
    pub fn handle(&self) -> &Handle<B> {
        &self.handle
    }

    /// Runs `future` as a task.
    pub fn spawn<F>(&self, future: F) -> JoinHandle<B, F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.handle.spawn(future)
    }

    /// Runs `func`, which may block, on the blocking pool.
    pub fn spawn_blocking<F, R>(&self, func: F) -> JoinHandle<B, R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.handle.spawn_blocking(func)
    }

    /// Blocks this thread until `future` completes.
    ///
    /// # Panics
    ///
    /// Panics on a worker of a runtime.
    #[track_caller]
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        let Some(backend) = &self.backend else { unreachable!("only a shutdown takes it, and consumes the runtime") };
        backend.block_on(future)
    }

    /// Makes this the runtime of the thread until the guard is dropped.
    pub fn enter(&self) -> EnterGuard<'_, B> {
        self.handle.enter()
    }

    /// Cancels the tasks, and waits at most `duration` for the polls and blocking calls that are running.
    pub fn shutdown_timeout(mut self, duration: Duration) {
        let Some(backend) = self.backend.take() else { return };
        backend.shutdown(Some(duration));
    }

    /// Cancels the tasks and waits for nothing.
    pub fn shutdown_background(self) {
        self.shutdown_timeout(Duration::ZERO);
    }

    /// A few numbers about the runtime.
    pub fn metrics(&self) -> RuntimeMetrics<B> {
        self.handle.metrics()
    }
}

impl<B: HandleImpl> Drop for Runtime<B> {
    fn drop(&mut self) {
        if let Some(backend) = self.backend.take() {
            backend.shutdown(None);
        }
    }
}

impl<B: HandleImpl> fmt::Debug for Runtime<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime").field("handle", &self.handle).finish_non_exhaustive()
    }
}

/// Settings of a [`LocalRuntime`] alone, of which there are none yet.
#[derive(Default, Debug)]
#[non_exhaustive]
pub struct LocalOptions {
    /// Not `Send`, as tokio's.
    _thread: PhantomData<*mut u8>,
}

/// A runtime of one thread, whose tasks need not be `Send`. It stays on the thread that made it.
#[derive(Debug)]
pub struct LocalRuntime<B: HandleImpl> {
    runtime: Runtime<B>,
    /// Behind the runtime, whose tasks are dropped first.
    _local: Local,
    _thread: PhantomData<*mut ()>,
}

thread_local! {
    /// The numbers of the living `LocalRuntime`s that this thread has made.
    static LOCAL: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Whether this thread has made the runtime `id`, as a [`LocalRuntime`].
pub(crate) fn is_local_here(id: u64) -> bool {
    LOCAL.try_with(|local| local.borrow().contains(&id)).unwrap_or(false)
}

/// An entry in `LOCAL`.
#[derive(Debug)]
struct Local(u64);

impl Local {
    fn new(id: u64) -> Self {
        LOCAL.with_borrow_mut(|local| local.push(id));
        Self(id)
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        // The list may be gone already, in the destructor of another thread-local. Then nobody finds the entry.
        let _ = LOCAL.try_with(|local| local.borrow_mut().retain(|id| *id != self.0));
    }
}

impl<B: HandleImpl> LocalRuntime<B> {
    /// A runtime of the calling thread.
    ///
    /// # Errors
    ///
    /// The system's error if it refuses a thread.
    pub fn new() -> io::Result<Self> {
        Builder::new_current_thread().enable_all().build_local(LocalOptions::default())
    }

    fn of(runtime: Runtime<B>) -> Self {
        let _local = Local::new(runtime.handle().backend().runtime_id());
        Self { runtime, _local, _thread: PhantomData }
    }

    /// A handle that spawns work here from any thread.
    pub fn handle(&self) -> &Handle<B> {
        self.runtime.handle()
    }

    /// Runs a future that is not `Send` as a task.
    pub fn spawn_local<F>(&self, future: F) -> JoinHandle<B, F::Output>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        JoinHandle::new(self.handle().backend().spawn_here(future))
    }

    /// Runs `future`, and the tasks, until `future` completes.
    #[track_caller]
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }
}
