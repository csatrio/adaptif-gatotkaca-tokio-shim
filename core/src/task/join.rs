//! The handles of a spawned task.

#![forbid(unsafe_code)]

use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use super::JoinError;
use super::coop::poll_proceed;
use crate::backend::{AbortHandleImpl, HandleImpl, JoinHandleImpl};

/// Which task, among those of its runtime.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct Id(u64);

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Awaits a task. Dropping it lets the task run on.
pub struct JoinHandle<B: HandleImpl, T>(B::JoinHandle<T>);

impl<B: HandleImpl, T> JoinHandle<B, T> {
    pub(crate) fn new(handle: B::JoinHandle<T>) -> Self {
        Self(handle)
    }

    /// Cancels the task. One that has finished keeps its output.
    pub fn abort(&self) {
        self.0.abort();
    }

    /// Whether the task has ended.
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }

    /// A handle that can only cancel the task.
    #[must_use = "abort handles do nothing unless `.abort` is called"]
    pub fn abort_handle(&self) -> AbortHandle<B> {
        AbortHandle(self.0.abort_handle())
    }

    /// Which task it is.
    pub fn id(&self) -> Id {
        Id(self.0.id())
    }

    /// Polls the task without taking from the budget.
    pub(super) fn poll_free(&mut self, cx: &mut Context<'_>) -> Poll<Result<T, JoinError>> {
        Pin::new(&mut self.0).poll(cx).map_err(|error| JoinError::new(self.id(), error))
    }
}

impl<B: HandleImpl, T> Future for JoinHandle<B, T> {
    type Output = Result<T, JoinError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let coop = ready!(poll_proceed(cx));
        let output = ready!(self.poll_free(cx));
        coop.made_progress();
        Poll::Ready(output)
    }
}

impl<B: HandleImpl, T> fmt::Debug for JoinHandle<B, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinHandle").field("id", &self.id()).finish()
    }
}

/// Cancels a task, without awaiting it.
pub struct AbortHandle<B: HandleImpl>(B::AbortHandle);

impl<B: HandleImpl> Clone for AbortHandle<B> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<B: HandleImpl> AbortHandle<B> {
    /// Cancels the task. One that has finished keeps its output.
    pub fn abort(&self) {
        self.0.abort();
    }

    /// Whether the task has ended.
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }

    /// Which task it is.
    pub fn id(&self) -> Id {
        Id(self.0.id())
    }
}

impl<B: HandleImpl> fmt::Debug for AbortHandle<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AbortHandle").field("id", &self.id()).finish()
    }
}
