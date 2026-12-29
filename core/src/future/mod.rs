//! What `join!` keeps its futures in.

// Of tokio's file, which stays as it is.
#![allow(clippy::undocumented_unsafe_blocks, clippy::manual_noop_waker)]

#[rustfmt::skip]
pub(crate) mod maybe_done;
