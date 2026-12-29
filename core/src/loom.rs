//! Where tokio's files take their locks from.

#![forbid(unsafe_code)]
#![allow(dead_code, reason = "depends on the features")]

pub(crate) mod sync {
    pub(crate) use std::sync::MutexGuard;
    use std::sync::PoisonError;

    /// std's lock without poisoning, as tokio's own wrapper: a panic of one user is not an error of the next.
    #[derive(Debug, Default)]
    pub(crate) struct Mutex<T>(std::sync::Mutex<T>);

    impl<T> Mutex<T> {
        pub(crate) const fn new(value: T) -> Self {
            Self(std::sync::Mutex::new(value))
        }

        pub(crate) fn lock(&self) -> MutexGuard<'_, T> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }
}
