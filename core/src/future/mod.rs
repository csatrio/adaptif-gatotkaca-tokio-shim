//! What `join!` keeps its futures in, and waiting for one without a runtime.

// Of tokio's file, which stays as it is.
#![allow(clippy::undocumented_unsafe_blocks, clippy::manual_noop_waker)]

#[cfg(feature = "macros")]
#[rustfmt::skip]
pub(crate) mod maybe_done;

/// Blocks this thread until `future` completes: for the calls of locks that are named `blocking_`.
///
/// # Panics
///
/// Panics on a thread that runs tasks.
#[cfg(feature = "sync")]
#[track_caller]
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread::{self, Thread};

    struct Unpark(Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    assert!(
        crate::task::coop::may_block(),
        "Cannot block the current thread from within a runtime. This happens because a function attempted to block the current thread while the \
         thread is being used to drive asynchronous tasks."
    );
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let (mut future, mut cx) = (std::pin::pin!(future), Context::from_waker(&waker));
    loop {
        // Without the budget of a task around it: once that is used up every poll would be `Pending`, for ever.
        match crate::task::coop::with_unconstrained(|| future.as_mut().poll(&mut cx)) {
            Poll::Ready(output) => return output,
            Poll::Pending => thread::park(),
        }
    }
}
