//! The macros, from outside of the crate. tokio's own tests of them run on a runtime, in adaptif-gatotkaca-snap.

#![cfg(all(feature = "macros", feature = "rt"))]
#![allow(clippy::unwrap_used, reason = "in a test, a missing value is the failure")]

mod support;

use std::cell::Cell;
use std::future::{pending, poll_fn, ready};
use std::task::Poll;

use adaptif_gatotkaca_tokio_shim::{join, select, task_local, try_join};
use support::{LEFT, block_on, poll_once};

#[test]
fn select_takes_the_branch_that_is_ready_and_whose_pattern_fits() {
    let name = block_on(async {
        select! {
            () = pending() => "never",
            None = ready(Some(1)) => "does not fit",
            Some(ref mut number) = ready(Some(2)), if true => { *number += 1; if *number == 3 { "fits" } else { "?" } }
            _ = ready(()), if false => "disabled",
        }
    });
    assert_eq!(name, "fits");
    let other = block_on(async {
        select! { Some(()) = ready(None) => 1, else => 2 }
    });
    assert_eq!(other, 2);
}

#[test]
fn select_starts_anywhere_unless_it_is_biased() {
    let pick = || {
        block_on(async {
            select! { () = ready(()) => 0, () = ready(()) => 1, () = ready(()) => 2 }
        })
    };
    let mut seen = [0; 3];
    for _ in 0..3000 {
        seen[pick()] += 1;
    }
    assert!(seen.iter().all(|count| *count > 800), "{seen:?}");
    for _ in 0..100 {
        assert_eq!(
            block_on(async {
                select! { biased; () = ready(()) => 0, () = ready(()) => 1 }
            }),
            0
        );
    }
}

#[test]
fn select_polls_nothing_without_a_budget_and_takes_none() {
    let polled = Cell::new(false);
    let future = || async {
        select! { () = async { polled.set(true) } => {} }
    };
    LEFT.set(Some(0));
    assert!(poll_once(future()).is_pending());
    assert!(!polled.get());
    LEFT.set(Some(1));
    assert!(poll_once(future()).is_ready());
    assert_eq!(LEFT.get(), Some(1));
}

#[test]
fn join_waits_for_all_and_evaluates_each_once() {
    let evaluated = Cell::new(0);
    let mut waited = false;
    let slow = poll_fn(move |cx| {
        if waited {
            return Poll::Ready("slow");
        }
        waited = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    });
    let fast = || {
        evaluated.set(evaluated.get() + 1);
        ready("fast")
    };
    assert_eq!(block_on(async { join!(slow, fast(),) }), ("slow", "fast"));
    assert_eq!(evaluated.get(), 1);
    block_on(async { join!() });
}

#[test]
fn try_join_ends_with_the_first_error() {
    let failed: Result<((), i32), &str> = block_on(async { try_join!(pending::<Result<(), _>>(), ready(Err("failed"))) });
    assert_eq!(failed, Err("failed"));
    let done: Result<(i32, char), &str> = block_on(async { try_join!(biased; ready(Ok(1)), ready(Ok('a'))) });
    assert_eq!(done, Ok((1, 'a')));
}

#[test]
fn a_task_local_is_there_while_its_future_is_polled() {
    task_local! {
        static DEPTH: u32;
        pub static NAME: String;
    }
    let inner = DEPTH.scope(2, async { DEPTH.get() });
    let seen = block_on(DEPTH.scope(1, async { (DEPTH.get(), inner.await, DEPTH.get()) }));
    assert_eq!(seen, (1, 2, 1));
    assert!(DEPTH.try_with(|_| ()).is_err());
    assert_eq!(NAME.sync_scope("a".to_owned(), || NAME.with(String::len)), 1);
}

/// What a macro expands to must not take the names of the caller's.
mod with_other_names {
    #![allow(dead_code, non_snake_case)]

    struct Result;
    struct Option;
    struct Poll;
    struct Pin;
    struct Future;
    fn Ready() {}

    #[test]
    fn the_macros_do_not_mind() {
        use adaptif_gatotkaca_tokio_shim as shim;
        let sum = super::block_on(async {
            let (a, b) = shim::join!(super::ready(1), super::ready(2));
            let c = shim::try_join!(super::ready(Ok::<_, ()>(3))).unwrap().0;
            a + b + c + shim::select! { four = super::ready(4) => four }
        });
        assert_eq!(sum, 10);
    }
}

/// `#[main]` and `#[test]` name `tokio`, or what `crate` says: here a stand-in that shows what they ask of a runtime.
mod attributes {
    pub mod stand_in {
        pub use adaptif_gatotkaca_tokio_shim::pin;

        pub mod runtime {
            use std::cell::RefCell;

            thread_local! {
                pub static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
            }

            pub struct Builder;

            fn ask(what: &str) -> Builder {
                ASKED.with_borrow_mut(|asked| asked.push(what.to_owned()));
                Builder
            }

            impl Builder {
                pub fn new_current_thread() -> Self {
                    ask("current_thread")
                }

                #[cfg(feature = "rt-multi-thread")]
                pub fn new_multi_thread() -> Self {
                    ask("multi_thread")
                }

                #[cfg(feature = "rt-multi-thread")]
                pub fn worker_threads(self, count: usize) -> Self {
                    ask(&format!("worker_threads {count}"))
                }

                pub fn enable_all(self) -> Self {
                    ask("enable_all")
                }

                #[allow(clippy::unnecessary_wraps, reason = "as the real one")]
                pub fn build(self) -> Result<Self, ()> {
                    Ok(ask("build"))
                }

                pub fn block_on<F: Future>(self, future: F) -> F::Output {
                    super::super::super::block_on(future)
                }
            }
        }
    }

    use stand_in::runtime::ASKED;

    #[adaptif_gatotkaca_tokio_shim::macros::test(crate = "self::stand_in")]
    async fn a_test_runs_on_the_thread() {
        std::future::ready(()).await;
        assert_eq!(ASKED.take(), ["current_thread", "enable_all", "build"]);
    }

    #[cfg(feature = "rt-multi-thread")]
    #[adaptif_gatotkaca_tokio_shim::macros::main(crate = "self::stand_in", worker_threads = 2)]
    async fn number() -> u32 {
        std::future::ready(7).await
    }

    #[cfg(feature = "rt-multi-thread")]
    #[test]
    fn main_runs_on_a_pool_and_returns_the_output() {
        assert_eq!(number(), 7);
        assert_eq!(ASKED.take(), ["multi_thread", "worker_threads 2", "enable_all", "build"]);
    }
}
