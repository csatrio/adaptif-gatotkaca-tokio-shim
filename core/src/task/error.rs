//! Why a task has no output.

#![forbid(unsafe_code)]

use std::any::Any;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, io};

use super::Id;
use crate::backend::TaskError;

/// The task was cancelled, or it panicked.
pub struct JoinError {
    repr: Repr,
    id: Id,
}

enum Repr {
    /// With the reason, if there was no thread to run it on. Tokio panics in `spawn_blocking` then.
    Cancelled(Option<Arc<io::Error>>),
    /// The lock is never contended: it only makes the error `Sync`.
    Panic(Mutex<Box<dyn Any + Send>>),
}

impl JoinError {
    pub(super) fn new(id: Id, error: TaskError) -> Self {
        let repr = match error {
            TaskError::Panicked(payload) => Repr::Panic(Mutex::new(payload)),
            TaskError::Cancelled(refusal) => Repr::Cancelled(refusal),
        };
        Self { repr, id }
    }

    /// Whether the task was cancelled.
    pub fn is_cancelled(&self) -> bool {
        matches!(self.repr, Repr::Cancelled(_))
    }

    /// Whether the task panicked.
    pub fn is_panic(&self) -> bool {
        matches!(self.repr, Repr::Panic(_))
    }

    /// What the task panicked with.
    ///
    /// # Panics
    ///
    /// Panics if the task did not.
    #[track_caller]
    pub fn into_panic(self) -> Box<dyn Any + Send + 'static> {
        self.try_into_panic().unwrap_or_else(|error| panic!("`JoinError` reason is not a panic.: {error:?}"))
    }

    /// What the task panicked with, or the error back if it did not.
    pub fn try_into_panic(self) -> Result<Box<dyn Any + Send + 'static>, Self> {
        match self.repr {
            Repr::Panic(payload) => Ok(payload.into_inner().unwrap_or_else(PoisonError::into_inner)),
            Repr::Cancelled(_) => Err(self),
        }
    }

    /// Which task.
    pub fn id(&self) -> Id {
        self.id
    }
}

/// The message of a panic that has one.
fn message(payload: &Mutex<Box<dyn Any + Send>>) -> Option<String> {
    let payload = payload.lock().unwrap_or_else(PoisonError::into_inner);
    payload.downcast_ref::<String>().cloned().or_else(|| payload.downcast_ref::<&'static str>().map(|text| (*text).to_owned()))
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.repr {
            Repr::Cancelled(None) => write!(f, "task {} was cancelled", self.id),
            Repr::Cancelled(Some(error)) => write!(f, "task {} was cancelled, as there is no thread for it: {error}", self.id),
            Repr::Panic(payload) => match message(payload) {
                Some(message) => write!(f, "task {} panicked with message {message:?}", self.id),
                None => write!(f, "task {} panicked", self.id),
            },
        }
    }
}

impl fmt::Debug for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.repr {
            Repr::Cancelled(None) => write!(f, "JoinError::Cancelled({:?})", self.id),
            Repr::Cancelled(Some(error)) => write!(f, "JoinError::Cancelled({:?}, {error:?})", self.id),
            Repr::Panic(payload) => match message(payload) {
                Some(message) => write!(f, "JoinError::Panic({:?}, {message:?}, ...)", self.id),
                None => write!(f, "JoinError::Panic({:?}, ...)", self.id),
            },
        }
    }
}

impl std::error::Error for JoinError {}

impl From<JoinError> for io::Error {
    fn from(error: JoinError) -> Self {
        super::into_io(match error.repr {
            Repr::Cancelled(refusal) => TaskError::Cancelled(refusal),
            Repr::Panic(payload) => TaskError::Panicked(payload.into_inner().unwrap_or_else(PoisonError::into_inner)),
        })
    }
}
