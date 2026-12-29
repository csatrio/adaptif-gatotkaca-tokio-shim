//! Starting work on the runtime of this thread.

#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::marker::PhantomData;
use std::task::Poll;

use super::JoinHandle;
use crate::backend::HandleImpl;

/// Runs `future` as a task.
///
/// # Panics
///
/// Panics outside a runtime.
#[track_caller]
pub fn spawn<B, F>(future: F) -> JoinHandle<B, F::Output>
where
    B: HandleImpl,
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    JoinHandle::new(crate::current::<B>().spawn(future))
}

/// Runs `f`, which may block, on the blocking pool.
///
/// # Panics
///
/// Panics outside a runtime.
#[track_caller]
pub fn spawn_blocking<B, F, R>(f: F) -> JoinHandle<B, R>
where
    B: HandleImpl,
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    JoinHandle::new(crate::current::<B>().spawn_blocking(f))
}

/// Runs a future that is not `Send` on this thread, which is in the `block_on` of a `LocalRuntime`.
///
/// # Panics
///
/// Panics outside a runtime, and on one that runs its tasks on a pool.
#[track_caller]
pub fn spawn_local<B, F>(future: F) -> JoinHandle<B, F::Output>
where
    B: HandleImpl,
    F: Future + 'static,
    F::Output: 'static,
{
    let handle = crate::current::<B>();
    assert!(handle.is_current_thread(), "`spawn_local` called from outside of a `task::LocalSet` or `runtime::LocalRuntime`");
    JoinHandle::new(handle.spawn_here(future))
}

/// Runs `f`, which may block, on this thread. Another one runs the other tasks meanwhile.
///
/// # Panics
///
/// Panics on a runtime that has only this thread, as tokio does.
#[track_caller]
pub fn block_in_place<B, F, R>(f: F) -> R
where
    B: HandleImpl,
    F: FnOnce() -> R,
{
    match B::try_current() {
        Some(handle) => {
            assert!(
                !(handle.is_current_thread() && handle.current_worker().is_some()),
                "can call blocking only when running on the multi-threaded runtime"
            );
            handle.block_in_place(f)
        }
        None => f(),
    }
}

/// Lets the other tasks run first.
pub async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|cx| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

/// tokio's set of local tasks, which is not here. `tokio-util` names the type in a signature, so it exists and has no value.
#[derive(Debug)]
pub struct LocalSet<B>(Infallible, PhantomData<B>);

impl<B: HandleImpl> LocalSet<B> {
    /// Cannot be called: there is no set.
    pub fn spawn_local<F>(&self, _: F) -> JoinHandle<B, F::Output>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        match self.0 {}
    }
}
