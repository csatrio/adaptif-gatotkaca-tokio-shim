//! Which readiness an operation needs.

#![forbid(unsafe_code)]

use std::ops::{BitOr, BitOrAssign};

/// Readiness to read, to write, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interest {
    readable: bool,
    writable: bool,
}

impl Interest {
    /// Readiness to read, a closed read half included.
    pub const READABLE: Self = Self { readable: true, writable: false };
    /// Readiness to write, a closed write half included.
    pub const WRITABLE: Self = Self { readable: false, writable: true };

    /// Whether it includes reading.
    pub const fn is_readable(self) -> bool {
        self.readable
    }

    /// Whether it includes writing.
    pub const fn is_writable(self) -> bool {
        self.writable
    }

    /// Both together.
    #[must_use = "this returns the result of the operation"]
    #[allow(clippy::should_implement_trait, reason = "tokio's name")]
    pub const fn add(self, other: Self) -> Self {
        Self { readable: self.readable || other.readable, writable: self.writable || other.writable }
    }
}

impl BitOr for Interest {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.add(other)
    }
}

impl BitOrAssign for Interest {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}
