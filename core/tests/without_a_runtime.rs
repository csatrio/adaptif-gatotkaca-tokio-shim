//! What works without a runtime: channels, buffers and the budget they take from. The rest is tested by the crates that bring a runtime.

#![cfg(all(feature = "io-util", feature = "sync"))]
#![allow(clippy::unwrap_used, reason = "in a test, a missing value is the failure")]

use std::cell::Cell;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

use adaptif_gatotkaca_tokio_shim::backend::CoopImpl;
use adaptif_gatotkaca_tokio_shim::io::{AsyncReadExt, AsyncWriteExt, duplex};
use adaptif_gatotkaca_tokio_shim::sync::{Semaphore, mpsc, oneshot};
use adaptif_gatotkaca_tokio_shim::task::coop;

thread_local! {
    /// What this thread's poll has left. `None`: no limit.
    static LEFT: Cell<Option<u32>> = const { Cell::new(None) };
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
}

adaptif_gatotkaca_tokio_shim::coop!(Budget);

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let (mut future, waker) = (pin!(future), Waker::from(Arc::new(Unpark(thread::current()))));
    loop {
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(output) => return output,
            Poll::Pending => thread::park(),
        }
    }
}

fn poll_once<F: Future>(future: F) -> Poll<F::Output> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn channels_join_two_threads() {
    let (tx, mut rx) = mpsc::channel(1);
    let (done, finished) = oneshot::channel();
    let sender = thread::spawn(move || {
        block_on(async {
            for number in 0..100 {
                tx.send(number).await.unwrap();
            }
        });
        done.send("sent").unwrap();
    });
    let sum = block_on(async {
        let mut sum = 0;
        while let Some(number) = rx.recv().await {
            sum += number;
        }
        sum
    });
    assert_eq!((sum, block_on(finished)), (4950, Ok("sent")));
    sender.join().unwrap();
}

#[test]
fn a_pipe_carries_bytes_and_ends() {
    let (mut near, mut far) = duplex(4);
    let writer = thread::spawn(move || {
        block_on(async {
            near.write_all(b"longer than the pipe").await.unwrap();
            near.shutdown().await.unwrap();
        });
    });
    let mut text = String::new();
    block_on(far.read_to_string(&mut text)).unwrap();
    assert_eq!(text, "longer than the pipe");
    writer.join().unwrap();
}

#[test]
fn the_budget_is_the_one_of_the_crate_that_brings_it() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    for number in 0..4 {
        tx.send(number).unwrap();
    }
    LEFT.set(Some(2));
    assert_eq!(poll_once(rx.recv()), Poll::Ready(Some(0)));
    assert_eq!(poll_once(rx.recv()), Poll::Ready(Some(1)));
    // There is a third message, but no budget.
    assert!(!coop::has_budget_remaining());
    assert_eq!(poll_once(rx.recv()), Poll::Pending);
    assert_eq!(poll_once(coop::unconstrained(rx.recv())), Poll::Ready(Some(2)));
    assert_eq!(LEFT.get(), Some(0), "put back afterwards");
}

#[test]
fn an_operation_that_waits_gives_its_unit_back() {
    LEFT.set(Some(5));
    let semaphore = Arc::new(Semaphore::new(0));
    assert!(poll_once(semaphore.acquire_owned()).is_pending());
    assert_eq!(LEFT.get(), Some(5));
}
