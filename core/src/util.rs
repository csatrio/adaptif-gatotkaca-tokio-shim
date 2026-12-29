//! Small things that tokio's files use.

#![forbid(unsafe_code)]
#![allow(dead_code, reason = "depends on the features")]

pub(crate) mod memchr {
    pub(crate) fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
        haystack.iter().position(|byte| *byte == needle)
    }
}

/// tokio's tracing, which is not here.
pub(crate) mod trace {
    use std::panic::Location;

    pub(crate) fn caller_location() -> Option<&'static Location<'static>> {
        None
    }
}
