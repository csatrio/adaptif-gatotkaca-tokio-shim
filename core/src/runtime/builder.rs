//! Settings of a runtime.

use std::io;
use std::marker::PhantomData;
use std::num::NonZeroUsize;

use super::{LocalOptions, LocalRuntime, Runtime};
use crate::backend::{HandleImpl, RuntimeConfig, RuntimeImpl};

/// Builds a [`Runtime`].
#[derive(Debug)]
pub struct Builder<B> {
    config: RuntimeConfig,
    _backend: PhantomData<fn() -> B>,
}

impl<B: HandleImpl> Builder<B> {
    fn new(current_thread: bool) -> Self {
        Self { config: RuntimeConfig { current_thread, ..RuntimeConfig::default() }, _backend: PhantomData }
    }

    /// For a runtime whose tasks run on the thread that is in `block_on`.
    pub fn new_current_thread() -> Self {
        Self::new(true)
    }

    /// For a runtime whose tasks run on a pool.
    #[cfg(feature = "rt-multi-thread")]
    pub fn new_multi_thread() -> Self {
        Self::new(false)
    }

    /// Does nothing: there always are I/O and timers.
    pub fn enable_all(&mut self) -> &mut Self {
        self
    }

    /// Does nothing: there always is I/O.
    pub fn enable_io(&mut self) -> &mut Self {
        self
    }

    /// Does nothing: there always are timers.
    pub fn enable_time(&mut self) -> &mut Self {
        self
    }

    /// How many threads poll tasks. Without effect on a current-thread runtime.
    ///
    /// # Panics
    ///
    /// Panics for zero.
    #[track_caller]
    pub fn worker_threads(&mut self, val: usize) -> &mut Self {
        assert!(val > 0, "Worker threads cannot be set to 0");
        self.config.worker_threads = NonZeroUsize::new(val);
        self
    }

    /// How many threads run blocking calls at most.
    ///
    /// # Panics
    ///
    /// Panics for zero.
    #[track_caller]
    pub fn max_blocking_threads(&mut self, val: usize) -> &mut Self {
        assert!(val > 0, "Max blocking threads cannot be set to 0");
        self.config.max_blocking_threads = NonZeroUsize::new(val);
        self
    }

    /// The runtime.
    ///
    /// # Errors
    ///
    /// The system's error if it refuses a thread.
    pub fn build(&mut self) -> io::Result<Runtime<B>> {
        B::Runtime::build(&self.config).map(Runtime::from_backend)
    }

    /// The runtime, for the calling thread alone.
    ///
    /// # Errors
    ///
    /// The system's error if it refuses a thread.
    ///
    /// # Panics
    ///
    /// Panics for a runtime whose tasks run on a pool.
    #[track_caller]
    pub fn build_local(&mut self, _options: LocalOptions) -> io::Result<LocalRuntime<B>> {
        assert!(self.config.current_thread, "multi_thread is not supported for LocalRuntime");
        self.build().map(LocalRuntime::of)
    }
}
