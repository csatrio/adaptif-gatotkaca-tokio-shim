//! Traits, helpers and types for asynchronous I/O. tokio's own code, but for [`Interest`].

// Of tokio's files, which stay as they are.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::undocumented_unsafe_blocks)]

#[rustfmt::skip]
mod async_buf_read;
#[rustfmt::skip]
mod async_read;
#[rustfmt::skip]
mod async_seek;
#[rustfmt::skip]
mod async_write;
#[cfg(all(feature = "fs", not(test)))]
#[allow(dead_code, reason = "only the buffer is used")]
#[rustfmt::skip]
pub(crate) mod blocking;
#[cfg(feature = "net")]
mod interest;
#[rustfmt::skip]
mod read_buf;

/// What `blocking.rs` runs on.
#[cfg(all(feature = "fs", not(test)))]
mod sys {
    pub(super) use crate::blocking::{JoinHandle as Blocking, spawn_blocking as run, spawn_mandatory_blocking};
}

pub use async_buf_read::AsyncBufRead;
pub use async_read::AsyncRead;
pub use async_seek::AsyncSeek;
pub use async_write::AsyncWrite;
#[cfg(feature = "net")]
pub use interest::Interest;
pub use read_buf::ReadBuf;
#[doc(no_inline)]
pub use std::io::{Error, ErrorKind, Result, SeekFrom};

#[cfg(feature = "io-util")]
#[rustfmt::skip]
mod join;
#[cfg(feature = "io-util")]
#[rustfmt::skip]
pub(crate) mod seek;
#[cfg(feature = "io-util")]
#[rustfmt::skip]
mod split;
#[cfg(feature = "io-util")]
#[rustfmt::skip]
// Clippy of Rust 1.101 reports it in tokio's `read_int.rs` and `write_int.rs`, which stay as they are.
#[allow(clippy::redundant_field_names)]
pub(crate) mod util;

#[cfg(feature = "io-util")]
#[allow(deprecated)]
pub use util::simplex;
#[cfg(feature = "io-util")]
pub use {
    join::{Join, join},
    split::{ReadHalf, WriteHalf, split},
    util::{
        AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader, BufStream, BufWriter, Chain, DuplexStream, Empty, Lines,
        Repeat, SimplexStream, Sink, Split, Take, copy, copy_bidirectional, copy_bidirectional_with_sizes, copy_buf, duplex, empty, repeat,
        sink,
    },
};
