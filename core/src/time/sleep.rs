//! Waits for an instant, on a timer of the runtime's.

#![forbid(unsafe_code)]

use std::fmt;
use std::panic::Location;
use std::pin::Pin;
use std::task::{Context, Poll};

use super::{Duration, Instant, far_future};
use crate::backend::{SleepImpl, TimeImpl, TimerUse};

/// Completes at an instant. From [`sleep`] and [`sleep_until`].
#[must_use = "futures do nothing unless you `.await` or poll them"]
pub struct Sleep<B: TimeImpl> {
    timer: B::Sleep,
    deadline: Instant,
}

/// Waits until `deadline`.
///
/// # Panics
///
/// Panics outside a runtime.
#[track_caller]
pub fn sleep_until<B: TimeImpl>(deadline: Instant) -> Sleep<B> {
    Sleep { timer: crate::current::<B>().sleep_until(deadline.into_std(), TimerUse::Sleep), deadline }
}

/// Waits for `duration`.
///
/// # Panics
///
/// Panics outside a runtime.
#[track_caller]
pub fn sleep<B: TimeImpl>(duration: Duration) -> Sleep<B> {
    sleep_until(Instant::now().checked_add(duration).unwrap_or_else(far_future))
}

impl<B: TimeImpl> Sleep<B> {
    /// For [`timeout`](super::timeout()), which the runtime may put on other timers.
    #[track_caller]
    pub(super) fn new_timeout(deadline: Instant, _: Option<&'static Location<'static>>) -> Self {
        Self { timer: crate::current::<B>().sleep_until(deadline.into_std(), TimerUse::Timeout), deadline }
    }

    /// When it completes.
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Whether the time has come.
    pub fn is_elapsed(&self) -> bool {
        self.timer.is_elapsed()
    }

    /// Completes at `deadline` instead, also if it has completed already.
    pub fn reset(mut self: Pin<&mut Self>, deadline: Instant) {
        self.deadline = deadline;
        self.timer.reset(deadline.into_std());
    }

    /// For [`Interval`](super::Interval), which polls again before it waits: here setting the time costs nothing until then.
    pub(super) fn set_deadline(self: Pin<&mut Self>, deadline: Instant) {
        self.reset(deadline);
    }
}

impl<B: TimeImpl> Future for Sleep<B> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        Pin::new(&mut self.timer).poll(cx)
    }
}

impl<B: TimeImpl> fmt::Debug for Sleep<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sleep").field("deadline", &self.deadline).finish_non_exhaustive()
    }
}
