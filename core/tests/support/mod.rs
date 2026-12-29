//! A budget and a way to wait, for tests without a runtime.

#![allow(dead_code, reason = "no test file uses all of it")]

use std::cell::Cell;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

use adaptif_gatotkaca_tokio_shim::backend::CoopImpl;

thread_local! {
    /// What this thread's poll has left. `None`: no limit.
    pub static LEFT: Cell<Option<u32>> = const { Cell::new(None) };
}

struct Budget;

impl CoopImpl for Budget {
    fn poll_proceed(cx: &mut Context<'_>) -> Poll<()> {
        match LEFT.get() {
            None => Poll::Ready(()),
            Some(0) => {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            Some(left) => {
                LEFT.set(Some(left - 1));
                Poll::Ready(())
            }
        }
    }

    fn give_back() {
        LEFT.set(LEFT.get().map(|left| left + 1));
    }

    fn has_remaining() -> bool {
        LEFT.get() != Some(0)
    }

    fn without(poll: &mut dyn FnMut()) {
        let left = LEFT.replace(None);
        poll();
        LEFT.set(left);
    }

    fn may_block() -> bool {
        LEFT.get().is_none()
    }
}

adaptif_gatotkaca_tokio_shim::coop!(Budget);

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

pub fn block_on<F: Future>(future: F) -> F::Output {
    let (mut future, waker) = (pin!(future), Waker::from(Arc::new(Unpark(thread::current()))));
    loop {
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(output) => return output,
            Poll::Pending => thread::park(),
        }
    }
}

pub fn poll_once<F: Future>(future: F) -> Poll<F::Output> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}
