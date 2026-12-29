//! Sleeps, timeouts and intervals. All but [`Sleep`] is tokio's own code; `interval.rs` and `timeout.rs` are made generic over the runtime.

// Of tokio's files, which stay as they are.
#![allow(clippy::expect_used, dead_code)]

#[rustfmt::skip]
mod interval;
#[rustfmt::skip]
pub mod error;
#[rustfmt::skip]
mod instant;
mod sleep;
#[rustfmt::skip]
mod timeout;

pub use instant::Instant;
pub use interval::{Interval, MissedTickBehavior, interval, interval_at};
pub use sleep::{Sleep, sleep, sleep_until};
#[doc(no_inline)]
pub use std::time::Duration;
pub use timeout::{Timeout, timeout, timeout_at};

/// Some thirty years: tokio's "never", for a time the clock cannot tell.
const FAR: Duration = Duration::from_secs(86_400 * 365 * 30);

fn far_future() -> Instant {
    Instant::now() + FAR
}

/// `delay`, short enough to be added to an instant.
fn safe_delay(delay: Duration) -> Duration {
    delay.min(FAR)
}
