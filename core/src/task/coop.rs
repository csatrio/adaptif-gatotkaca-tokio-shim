//! The cooperative budget of a task: the backend's, found by the linker.

use std::cell::Cell;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

// SAFETY: `coop!` is the one place that defines these names, with these signatures, and it defines them as safe functions. They carry the name
// and the version of this crate, so that nobody else has them by accident.
unsafe extern "Rust" {
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_poll_proceed(cx: &mut Context<'_>) -> Poll<()>;
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_give_back();
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_has_remaining() -> bool;
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_without(poll: &mut dyn FnMut());
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_may_block() -> bool;
}

/// Makes a [`CoopImpl`](crate::backend::CoopImpl) the budget of the program. [`tokio!`](crate::tokio!) does it, too.
#[macro_export]
macro_rules! coop {
    ($backend:ty) => {
        const _: () = {
            use ::std::task::{Context, Poll};
            use $crate::backend::CoopImpl;

            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_poll_proceed(cx: &mut Context<'_>) -> Poll<()> {
                <$backend as CoopImpl>::poll_proceed(cx)
            }

            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_give_back() {
                <$backend as CoopImpl>::give_back();
            }

            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_has_remaining() -> bool {
                <$backend as CoopImpl>::has_remaining()
            }

            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_without(poll: &mut dyn FnMut()) {
                <$backend as CoopImpl>::without(poll);
            }

            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_may_block() -> bool {
                <$backend as CoopImpl>::may_block()
            }
        };
    };
}

/// Gives the unit back that [`poll_proceed`] took, unless the operation [made progress](Self::made_progress).
#[derive(Debug)]
#[must_use]
pub struct RestoreOnPending {
    progress: Cell<bool>,
    /// The budget belongs to the thread.
    _thread: PhantomData<*mut ()>,
}

impl RestoreOnPending {
    /// The operation got somewhere: the unit is spent.
    pub fn made_progress(&self) {
        self.progress.set(true);
    }
}

impl Drop for RestoreOnPending {
    fn drop(&mut self) {
        if !self.progress.get() {
            __adaptif_gatotkaca_tokio_shim_0_1_give_back();
        }
    }
}

/// Takes one unit of the budget. With none left the task is woken again and `Pending` returned, which the caller returns too.
pub fn poll_proceed(cx: &mut Context<'_>) -> Poll<RestoreOnPending> {
    __adaptif_gatotkaca_tokio_shim_0_1_poll_proceed(cx).map(|()| RestoreOnPending { progress: Cell::new(false), _thread: PhantomData })
}

/// Ready if the task has budget left, of which it takes nothing. Otherwise the task is woken again and `Pending` returned.
#[cfg(feature = "macros")]
pub(crate) fn poll_budget_available(cx: &mut Context<'_>) -> Poll<()> {
    if has_budget_remaining() { Poll::Ready(()) } else { __adaptif_gatotkaca_tokio_shim_0_1_poll_proceed(cx) }
}

/// Whether this thread may be blocked: it runs no tasks.
#[cfg(feature = "sync")]
pub(crate) fn may_block() -> bool {
    __adaptif_gatotkaca_tokio_shim_0_1_may_block()
}

/// Whether the task has budget left. `true` outside a task.
pub fn has_budget_remaining() -> bool {
    __adaptif_gatotkaca_tokio_shim_0_1_has_remaining()
}

#[allow(dead_code, reason = "depends on the features")]
pub(crate) fn with_unconstrained<R>(poll: impl FnOnce() -> R) -> R {
    let (mut poll, mut result) = (Some(poll), None);
    __adaptif_gatotkaca_tokio_shim_0_1_without(&mut || {
        if let Some(poll) = poll.take() {
            result = Some(poll());
        }
    });
    result.unwrap_or_else(|| unreachable!("`CoopImpl::without` calls what it is given"))
}

#[cfg(feature = "sync")]
pin_project_lite::pin_project! {
    /// A future that takes one unit of the budget when it completes. From [`cooperative`].
    #[derive(Debug)]
    #[must_use = "futures do nothing unless polled"]
    pub struct Coop<F> {
        #[pin]
        future: F,
    }
}

#[cfg(feature = "sync")]
impl<F: Future> Future for Coop<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let coop = std::task::ready!(poll_proceed(cx));
        let output = std::task::ready!(self.project().future.poll(cx));
        coop.made_progress();
        Poll::Ready(output)
    }
}

/// Lets `future` take part in the budget: it is not polled without one.
#[cfg(feature = "sync")]
pub fn cooperative<F: Future>(future: F) -> Coop<F> {
    Coop { future }
}

/// A future polled without a budget. From [`unconstrained`].
///
/// The future is boxed: pinning it in place would need unsafe code.
#[must_use = "futures do nothing unless polled"]
#[derive(Debug)]
pub struct Unconstrained<F>(Pin<Box<F>>);

impl<F: Future> Future for Unconstrained<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        with_unconstrained(|| self.0.as_mut().poll(cx))
    }
}

/// Polls `inner` without a budget.
pub fn unconstrained<F: Future>(inner: F) -> Unconstrained<F> {
    Unconstrained(Box::pin(inner))
}

/// Spends one unit of the budget, and lets other tasks run first if there is none.
pub async fn consume_budget() {
    std::future::poll_fn(__adaptif_gatotkaca_tokio_shim_0_1_poll_proceed).await;
}
