//! The `cfg_*` macros that tokio's files use, and tokio's macros: `pin!` written here, the others its own. `task_local!` is in `task/`.
//!
//! `tokio!` gives them to the crate `tokio`. What they expand to names this crate, but for [`main`] and [`test`](macro@test), which name `tokio`.

#![forbid(unsafe_code)]
#![allow(unused_macros, reason = "depends on the features")]

macro_rules! cfg_io_util {
    ($($item:item)*) => { $( #[cfg(feature = "io-util")] $item )* };
}

macro_rules! cfg_not_io_util {
    ($($item:item)*) => { $( #[cfg(not(feature = "io-util"))] $item )* };
}

macro_rules! cfg_macros {
    ($($item:item)*) => { $( #[cfg(feature = "macros")] $item )* };
}

/// There is always a budget.
macro_rules! cfg_coop {
    ($($item:item)*) => { $($item)* };
}

macro_rules! cfg_not_coop {
    ($($item:item)*) => {};
}

/// There are no child processes here.
macro_rules! cfg_process {
    ($($item:item)*) => {};
}

/// Pins a value on the stack.
#[macro_export]
macro_rules! pin {
    ($($x:ident),*) => { $(
        #[allow(unused_mut)]
        let mut $x = ::std::pin::pin!($x);
    )* };
    ($( let $x:ident = $init:expr; )*) => { $(
        let $x = $init;
        $crate::pin!($x);
    )* };
}

#[cfg(feature = "macros")]
#[rustfmt::skip]
mod join;
#[cfg(feature = "macros")]
#[rustfmt::skip]
mod select;
#[rustfmt::skip]
#[allow(missing_docs)]
pub mod support;
#[cfg(feature = "macros")]
#[rustfmt::skip]
mod try_join;

// By the features of this crate, as tokio does it by its own.
#[cfg(all(feature = "macros", feature = "rt-multi-thread"))]
pub use tokio_macros::{main, test};
#[cfg(all(feature = "macros", not(feature = "rt")))]
pub use tokio_macros::{main_fail as main, test_fail as test};
#[cfg(all(feature = "macros", feature = "rt", not(feature = "rt-multi-thread")))]
pub use tokio_macros::{main_rt as main, test_rt as test};
