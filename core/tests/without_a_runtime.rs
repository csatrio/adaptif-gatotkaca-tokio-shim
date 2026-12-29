//! What works without a runtime: channels, buffers and the budget they take from. The rest is tested by the crates that bring a runtime.

#![cfg(all(feature = "io-util", feature = "sync"))]
#![allow(clippy::unwrap_used, reason = "in a test, a missing value is the failure")]

mod support;

use std::sync::Arc;
use std::task::Poll;
use std::thread;

use adaptif_gatotkaca_tokio_shim::io::{AsyncReadExt, AsyncWriteExt, duplex};
use adaptif_gatotkaca_tokio_shim::sync::{Semaphore, mpsc, oneshot};
use adaptif_gatotkaca_tokio_shim::task::coop;
use support::{LEFT, block_on, poll_once};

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

#[test]
fn who_has_no_budget_left_keeps_its_place_in_the_queue() {
    let semaphore = Arc::new(Semaphore::new(1));
    LEFT.set(Some(0));
    // It has the permit, and cannot be told.
    let mut first = Box::pin(semaphore.acquire());
    assert!(poll_once(first.as_mut()).is_pending());
    LEFT.set(None);
    assert!(semaphore.try_acquire().is_err());
    let mut second = Box::pin(semaphore.acquire());
    assert!(poll_once(second.as_mut()).is_pending());
    assert!(matches!(poll_once(first.as_mut()), Poll::Ready(Ok(_))), "and the permit goes back at once");
    assert!(poll_once(second.as_mut()).is_ready());
    // Given up while it holds one.
    LEFT.set(Some(0));
    let mut third = Box::pin(semaphore.acquire());
    assert!(poll_once(third.as_mut()).is_pending());
    LEFT.set(None);
    drop(third);
    assert_eq!(semaphore.available_permits(), 1);
}
