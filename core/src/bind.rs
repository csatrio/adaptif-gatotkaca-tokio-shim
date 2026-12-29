//! Writes the modules of a crate named `tokio`.

/// Writes tokio's modules in the root of a crate named `tokio`, on the runtime that `$backend` is a handle to: a type that implements the traits
/// of [`backend`](crate::backend), given by its path from `crate`. It makes the budget of `$backend` that of the program, too.
///
/// Which modules, depends on the features of the crate that calls it. They have tokio's names, and each turns on that of this crate.
#[macro_export]
macro_rules! tokio {
    ($backend:ty) => {
        $crate::coop!($backend);

        #[cfg(feature = "rt")]
        pub use task::spawn;
        pub use $crate::pin;
        #[cfg(feature = "rt")]
        pub use $crate::task_local;
        #[cfg(feature = "macros")]
        pub use $crate::{
            join,
            macros::{main, test},
            select, try_join,
        };

        #[cfg(feature = "fs")]
        $crate::blocking!($backend);

        /// Files.
        #[cfg(feature = "fs")]
        pub mod fs {
            pub use $crate::fs::*;
        }

        /// Traits, helpers and types for asynchronous I/O.
        pub mod io {
            pub use $crate::io::*;
        }

        /// Sockets.
        #[cfg(feature = "net")]
        pub mod net {
            pub use $crate::net::ToSocketAddrs;

            /// A TCP connection.
            pub type TcpStream = $crate::net::TcpStream<$backend>;
            /// A listening TCP socket.
            pub type TcpListener = $crate::net::TcpListener<$backend>;
            /// A TCP socket that is neither listening nor connected yet.
            pub type TcpSocket = $crate::net::TcpSocket<$backend>;
            /// A UDP socket.
            pub type UdpSocket = $crate::net::UdpSocket<$backend>;
            #[cfg(unix)]
            pub use unix::{UnixListener, UnixStream};

            /// The addresses of `host`. A name is looked up on the blocking pool.
            ///
            /// # Errors
            ///
            /// The error of the lookup.
            pub async fn lookup_host<T: ToSocketAddrs>(host: T) -> ::std::io::Result<impl Iterator<Item = ::std::net::SocketAddr>> {
                $crate::net::lookup_host::<$backend, T>(host).await
            }

            /// Unix-domain sockets.
            #[cfg(unix)]
            pub mod unix {
                pub use $crate::net::unix::{SocketAddr, UCred};

                /// A Unix-domain connection.
                pub type UnixStream = $crate::net::unix::UnixStream<$backend>;
                /// A Unix-domain listener.
                pub type UnixListener = $crate::net::unix::UnixListener<$backend>;
            }

            /// Named pipes.
            #[cfg(windows)]
            pub mod windows {
                pub use $crate::net::windows::*;
            }
        }

        /// The runtime.
        #[cfg(feature = "rt")]
        pub mod runtime {
            pub use $crate::runtime::{Id, LocalOptions, RuntimeFlavor, TryCurrentError};

            /// A runtime.
            pub type Runtime = $crate::runtime::Runtime<$backend>;
            /// A runtime of one thread.
            pub type LocalRuntime = $crate::runtime::LocalRuntime<$backend>;
            /// Builds a [`Runtime`].
            pub type Builder = $crate::runtime::Builder<$backend>;
            /// A handle to a runtime.
            pub type Handle = $crate::runtime::Handle<$backend>;
            /// Puts the runtime back that was the thread's before.
            pub type EnterGuard<'a> = $crate::runtime::EnterGuard<'a, $backend>;
            /// Numbers about a runtime.
            pub type RuntimeMetrics = $crate::runtime::RuntimeMetrics<$backend>;

            /// The index of the worker this thread is, `None` outside a runtime.
            pub fn worker_index() -> Option<usize> {
                $crate::runtime::worker_index::<$backend>()
            }
        }

        /// Channels and locks for tasks.
        #[cfg(feature = "sync")]
        pub mod sync {
            pub use $crate::sync::*;
        }

        /// Asynchronous tasks.
        pub mod task {
            /// The cooperative budget of a task.
            pub mod coop {
                #[cfg(feature = "sync")]
                pub use $crate::task::coop::{Coop, cooperative};
                pub use $crate::task::coop::{RestoreOnPending, has_budget_remaining, poll_proceed};
                #[cfg(feature = "rt")]
                pub use $crate::task::coop::{Unconstrained, consume_budget, unconstrained};
            }

            #[cfg(feature = "rt")]
            pub use $crate::task::{Id, JoinError, LocalKey, consume_budget, futures, unconstrained, yield_now};

            /// Awaits a task.
            #[cfg(feature = "rt")]
            pub type JoinHandle<T> = $crate::task::JoinHandle<$backend, T>;
            /// Cancels a task.
            #[cfg(feature = "rt")]
            pub type AbortHandle = $crate::task::AbortHandle<$backend>;
            /// Tasks that are awaited together.
            #[cfg(feature = "rt")]
            pub type JoinSet<T> = $crate::task::JoinSet<$backend, T>;
            /// tokio's set of local tasks, which has no value here.
            #[cfg(feature = "rt")]
            pub type LocalSet = $crate::task::LocalSet<$backend>;

            /// Runs `future` as a task.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[cfg(feature = "rt")]
            #[track_caller]
            pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
            where
                F: ::std::future::Future + Send + 'static,
                F::Output: Send + 'static,
            {
                $crate::task::spawn(future)
            }

            /// Runs `f`, which may block, on the blocking pool.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[cfg(feature = "rt")]
            #[track_caller]
            pub fn spawn_blocking<F, R>(f: F) -> JoinHandle<R>
            where
                F: FnOnce() -> R + Send + 'static,
                R: Send + 'static,
            {
                $crate::task::spawn_blocking(f)
            }

            /// Runs a future that is not `Send` on this thread, which is in the `block_on` of a `LocalRuntime`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime, and on one that runs its tasks on a pool.
            #[cfg(feature = "rt")]
            #[track_caller]
            pub fn spawn_local<F>(future: F) -> JoinHandle<F::Output>
            where
                F: ::std::future::Future + 'static,
                F::Output: 'static,
            {
                $crate::task::spawn_local(future)
            }

            /// Runs `f`, which may block, on this thread. Another one runs the other tasks meanwhile.
            ///
            /// # Panics
            ///
            /// Panics on a runtime that has only this thread.
            #[cfg(feature = "rt")]
            #[track_caller]
            pub fn block_in_place<F, R>(f: F) -> R
            where
                F: FnOnce() -> R,
            {
                $crate::task::block_in_place::<$backend, F, R>(f)
            }
        }

        /// Sleeps, timeouts and intervals.
        #[cfg(feature = "time")]
        pub mod time {
            use ::std::future::IntoFuture;

            pub use $crate::time::{Duration, Instant, MissedTickBehavior, error};

            /// Completes at an instant.
            pub type Sleep = $crate::time::Sleep<$backend>;
            /// Ticks with a period.
            pub type Interval = $crate::time::Interval<$backend>;
            /// A future with a limit of time.
            pub type Timeout<T> = $crate::time::Timeout<$backend, T>;

            /// Waits for `duration`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[track_caller]
            pub fn sleep(duration: Duration) -> Sleep {
                $crate::time::sleep(duration)
            }

            /// Waits until `deadline`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[track_caller]
            pub fn sleep_until(deadline: Instant) -> Sleep {
                $crate::time::sleep_until(deadline)
            }

            /// Ticks every `period`, the first time at once.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime, and if `period` is zero.
            #[track_caller]
            pub fn interval(period: Duration) -> Interval {
                $crate::time::interval(period)
            }

            /// Ticks every `period`, the first time at `start`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime, and if `period` is zero.
            #[track_caller]
            pub fn interval_at(start: Instant, period: Duration) -> Interval {
                $crate::time::interval_at(start, period)
            }

            /// Gives `future` no more than `duration`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[track_caller]
            pub fn timeout<F: IntoFuture>(duration: Duration, future: F) -> Timeout<F::IntoFuture> {
                $crate::time::timeout(duration, future)
            }

            /// Gives `future` until `deadline`.
            ///
            /// # Panics
            ///
            /// Panics outside a runtime.
            #[track_caller]
            pub fn timeout_at<F: IntoFuture>(deadline: Instant, future: F) -> Timeout<F::IntoFuture> {
                $crate::time::timeout_at(deadline, future)
            }
        }
    };
}
