//! Work that may block, on the runtime of this thread. tokio's files of `fs/` start it here, and have no runtime in their types: the backend's
//! is found by the linker, as the budget is (`task::coop`).

use std::fmt;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use crate::sync::oneshot;

// SAFETY: `blocking!` is the one place that defines this name, with this signature, and it defines it as a safe function. It carries the name and
// the version of this crate, so that nobody else has it by accident.
unsafe extern "Rust" {
    safe fn __adaptif_gatotkaca_tokio_shim_0_1_spawn_blocking(work: Box<dyn FnOnce() + Send>, mandatory: bool);
}

/// Makes a [`HandleImpl`](crate::backend::HandleImpl) the one that runs the blocking calls of files. [`tokio!`](crate::tokio!) does it, too.
#[macro_export]
macro_rules! blocking {
    ($backend:ty) => {
        const _: () = {
            #[unsafe(no_mangle)]
            extern "Rust" fn __adaptif_gatotkaca_tokio_shim_0_1_spawn_blocking(
                work: ::std::boxed::Box<dyn ::std::ops::FnOnce() + ::std::marker::Send>,
                mandatory: bool,
            ) {
                // Its end is told by the channel in `work`, also if it is dropped without having run.
                $crate::runtime::Handle::<$backend>::current().spawn_detached(work, mandatory);
            }
        };
    };
}

/// Runs `work` on the blocking pool.
///
/// # Panics
///
/// Panics outside a runtime.
pub(crate) fn spawn_blocking<F, R>(work: F) -> JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let (done, output) = oneshot::channel();
    __adaptif_gatotkaca_tokio_shim_0_1_spawn_blocking(
        Box::new(move || {
            // Nobody may be waiting any more.
            let _ = done.send(work());
        }),
        false,
    );
    JoinHandle(output)
}

/// As [`spawn_blocking`], for work that must be done, such as writing what a file has taken: it runs also if the runtime ends before it began. If the
/// backend drops it all the same, as it has no thread for it, it runs there and then.
#[allow(clippy::unnecessary_wraps, reason = "tokio's signature")]
pub(crate) fn spawn_mandatory_blocking<F, R>(work: F) -> Option<JoinHandle<R>>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    struct Mandatory<F: FnOnce()>(Option<F>);

    impl<F: FnOnce()> Drop for Mandatory<F> {
        fn drop(&mut self) {
            if let Some(work) = self.0.take() {
                work();
            }
        }
    }

    let (done, output) = oneshot::channel();
    let work = Mandatory(Some(move || {
        // Nobody may be waiting any more.
        let _ = done.send(work());
    }));
    __adaptif_gatotkaca_tokio_shim_0_1_spawn_blocking(Box::new(move || drop(work)), true);
    Some(JoinHandle(output))
}

/// Awaits the work. Dropping it lets the work go on.
pub(crate) struct JoinHandle<T>(oneshot::Receiver<T>);

impl<T> Future for JoinHandle<T> {
    type Output = Result<T, JoinError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map_err(|_| JoinError)
    }
}

impl<T> fmt::Debug for JoinHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinHandle").finish_non_exhaustive()
    }
}

/// The work panicked, or was dropped before it ran.
#[derive(Debug)]
pub(crate) struct JoinError;

impl From<JoinError> for io::Error {
    fn from(_: JoinError) -> Self {
        Self::other("background task failed")
    }
}
