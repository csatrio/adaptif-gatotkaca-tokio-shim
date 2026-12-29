//! The hook of tokio's task dumps, which are not here.

#![forbid(unsafe_code)]
#![allow(dead_code, reason = "depends on the features")]

use std::task::{Context, Poll};

pub(crate) fn trace_leaf(_: &mut Context<'_>) -> Poll<()> {
    Poll::Ready(())
}

#[allow(clippy::unused_async, reason = "tokio's signature")]
pub(crate) async fn async_trace_leaf() {}
