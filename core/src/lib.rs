//! The API of [tokio](https://github.com/tokio-rs/tokio) without a runtime, for a crate that brings one.
//!
//! It has what `gatotkaca-web` and `reqwest` need. [`io`] and [`sync`] need no runtime. What does ([`time`], and with their features `net`, `runtime`, `task` and `fs`) is generic over
//! the traits of [`backend`]. A crate named `tokio` implements them on its runtime, and [`tokio!`](crate::tokio!) writes tokio's modules in it:
//!
//! ```ignore
//! #[derive(Clone, Debug)]
//! pub struct Backend(my_runtime::Handle);
//! // impl CoopImpl, HandleImpl, TimeImpl and NetImpl for Backend
//! adaptif_gatotkaca_tokio_shim::tokio!(crate::Backend);
//! ```
//!
//! This crate knows no runtime, so nothing goes round in a circle: `tokio` depends on it and on the runtime, and neither of those on anything
//! named tokio. Calls are dispatched statically, and no socket or timer is boxed for it.
//!
//! What is not here is an error of the compiler, not a surprise at run time. Files that are copies of tokio's are listed in `scripts/copies.py`.

#[macro_use]
#[doc(hidden)]
pub mod macros;
mod bind;
#[cfg(any(feature = "macros", feature = "sync"))]
mod future;
mod loom;
mod trace;
mod util;

pub mod backend;
// tokio's unit tests of its files want mocks, which are not here.
#[cfg(all(feature = "fs", not(test)))]
mod blocking;
#[cfg(all(feature = "fs", not(test)))]
pub mod fs;
pub mod io;
#[cfg(feature = "net")]
pub mod net;
#[cfg(feature = "rt")]
pub mod runtime;
#[cfg(feature = "sync")]
pub mod sync;
pub mod task;
#[cfg(feature = "time")]
pub mod time;

#[cfg(all(feature = "fs", windows))]
pub(crate) use std::os;

/// `select!` looks for these two here.
#[cfg(feature = "macros")]
#[doc(hidden)]
pub use tokio_macros::{select_priv_clean_pattern, select_priv_declare_output_enum};

/// Used by the tests in tokio's files.
#[cfg(all(test, feature = "io-util"))]
fn is_unpin<T: Unpin>() {}

/// What a thread without a runtime is told, in tokio's words.
const NO_RUNTIME: &str = "there is no reactor running, must be called from the context of a Tokio 1.x runtime";

/// The runtime of this thread.
#[allow(dead_code, reason = "depends on the features")]
#[track_caller]
fn current<B: backend::HandleImpl>() -> B {
    B::try_current().unwrap_or_else(|| panic!("{NO_RUNTIME}"))
}

/// For the tests in tokio's files, which need no budget.
#[cfg(test)]
mod no_budget {
    use std::task::{Context, Poll};

    struct Unlimited;

    impl crate::backend::CoopImpl for Unlimited {
        fn poll_proceed(_: &mut Context<'_>) -> Poll<()> {
            Poll::Ready(())
        }

        fn give_back() {}

        fn has_remaining() -> bool {
            true
        }

        fn without(poll: &mut dyn FnMut()) {
            poll();
        }

        fn may_block() -> bool {
            true
        }
    }

    crate::coop!(Unlimited);
}
