//! The `cfg_*` macros that tokio's files use, and `pin!`.

#![forbid(unsafe_code)]
#![allow(unused_macros, reason = "depends on the features")]

macro_rules! cfg_io_util {
    ($($item:item)*) => { $( #[cfg(feature = "io-util")] $item )* };
}

macro_rules! cfg_not_io_util {
    ($($item:item)*) => { $( #[cfg(not(feature = "io-util"))] $item )* };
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
