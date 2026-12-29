//! What a runtime implements to be tokio's.
//!
//! [`HandleImpl`] is the root: a handle to the runtime, of a type of the implementing crate. The other traits belong to the objects it makes.
//! Every method has the meaning of tokio's of that name, unless it says otherwise.

#![forbid(unsafe_code)]

use std::any::Any;
use std::fmt::Debug;
use std::io;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

/// The cooperative budget of the task that this thread polls. The runtime gives a task a full one for each poll.
///
/// Channels and buffers use it too, which know no runtime. They find it when the program is linked, through [`coop!`](crate::coop!): without a
/// budget, or with two, there is no program.
pub trait CoopImpl {
    /// Takes one unit. With none left it wakes the task and returns `Pending`. Always ready outside a task.
    fn poll_proceed(cx: &mut Context<'_>) -> Poll<()>;

    /// Gives one unit back, for an operation that has to wait.
    fn give_back();

    /// Whether there is a unit left. `true` outside a task.
    fn has_remaining() -> bool;

    /// Calls `poll` once, without a budget.
    fn without(poll: &mut dyn FnMut());

    /// Whether this thread may be blocked: `false` where it would keep tasks from running.
    fn may_block() -> bool;
}

/// The settings of a runtime.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct RuntimeConfig {
    /// Tasks run on the thread that is in `block_on`, and not on a pool.
    pub current_thread: bool,
    /// How many threads poll tasks. `None`: the runtime decides.
    pub worker_threads: Option<NonZeroUsize>,
    /// How many threads run blocking calls at most. `None`: the runtime decides.
    pub max_blocking_threads: Option<NonZeroUsize>,
}

/// A runtime that this program owns.
pub trait RuntimeImpl: Sized {
    /// The handle to it.
    type Handle: HandleImpl<Runtime = Self>;

    /// Starts one.
    ///
    /// # Errors
    ///
    /// The system's error if it refuses a thread.
    fn build(config: &RuntimeConfig) -> io::Result<Self>;

    /// A handle to it.
    fn handle(&self) -> Self::Handle;

    /// Blocks this thread until `future` completes.
    fn block_on<F: Future>(&self, future: F) -> F::Output;

    /// Cancels the tasks, and waits until the polls and blocking calls that were running have returned, but no longer than `timeout`.
    fn shutdown(self, timeout: Option<Duration>);
}

/// A handle to a runtime, and its tasks.
pub trait HandleImpl: CoopImpl + Clone + Debug + Send + Sync + Unpin + 'static {
    /// The runtime.
    type Runtime: RuntimeImpl<Handle = Self>;
    /// Puts back what [`enter`](Self::enter) changed.
    type EnterGuard: Debug;
    /// Awaits a task.
    type JoinHandle<T>: JoinHandleImpl<T, AbortHandle = Self::AbortHandle>;
    /// Cancels a task.
    type AbortHandle: AbortHandleImpl;

    /// The runtime of this thread.
    fn try_current() -> Option<Self>;

    /// Makes this the runtime of the thread until the guard is dropped.
    fn enter(&self) -> Self::EnterGuard;

    /// Blocks this thread until `future` completes. It panics on a thread that may not be blocked.
    fn block_on<F: Future>(&self, future: F) -> F::Output;

    /// Runs `future` as a task.
    fn spawn<F>(&self, future: F) -> Self::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static;

    /// Runs `future`, which is not `Send`, as a task of this thread. Only called on a runtime whose tasks run on the thread in `block_on`.
    fn spawn_here<F>(&self, future: F) -> Self::JoinHandle<F::Output>
    where
        F: Future + 'static,
        F::Output: 'static;

    /// Runs `work`, which may block, on another thread.
    fn spawn_blocking<F, R>(&self, work: F) -> Self::JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static;

    /// As [`spawn_blocking`](Self::spawn_blocking), for work that nobody awaits. It runs also if the runtime ends before it began.
    fn spawn_mandatory_blocking(&self, work: impl FnOnce() + Send + 'static);

    /// Runs `work`, which may block, on this thread. Another one runs the other tasks meanwhile. Not called on a worker of a current-thread
    /// runtime.
    fn block_in_place<R>(&self, work: impl FnOnce() -> R) -> R;

    /// Whether tasks run on the thread that is in `block_on`.
    fn is_current_thread(&self) -> bool;

    /// The index of the worker that polls a task on this thread, `None` if none does.
    fn current_worker(&self) -> Option<usize>;

    /// Whether this thread is in the `block_on` that runs the tasks of a current-thread runtime.
    fn is_driven_here(&self) -> bool;

    /// The number of the runtime, its own within the process.
    fn runtime_id(&self) -> u64;

    /// How many workers there are.
    fn worker_count(&self) -> usize;

    /// Tasks and blocking calls that have not ended.
    fn live_tasks(&self) -> usize;
}

/// Why a task has no output.
#[derive(Debug)]
pub enum TaskError {
    /// It was cancelled. With the reason, if there was no thread to run it on.
    Cancelled(Option<Arc<io::Error>>),
    /// It panicked, with this.
    Panicked(Box<dyn Any + Send>),
}

/// Awaits a task. Dropping it lets the task run on. It takes nothing from the budget.
pub trait JoinHandleImpl<T>: Future<Output = Result<T, TaskError>> + Unpin {
    /// Cancels the task.
    type AbortHandle: AbortHandleImpl;

    /// Cancels the task. One that has finished keeps its output.
    fn abort(&self);

    /// Whether the task has ended.
    fn is_finished(&self) -> bool;

    /// A handle that can only cancel the task.
    fn abort_handle(&self) -> Self::AbortHandle;

    /// The number of the task, its own within the runtime.
    fn id(&self) -> u64;
}

/// Cancels a task.
pub trait AbortHandleImpl: Clone {
    /// Cancels the task. One that has finished keeps its output.
    fn abort(&self);

    /// Whether the task has ended.
    fn is_finished(&self) -> bool;

    /// The number of the task, its own within the runtime.
    fn id(&self) -> u64;
}

/// What a timer is for. A runtime with more than one kind of timers may choose by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerUse {
    /// `sleep` and `interval`.
    Sleep,
    /// `timeout`, which mostly bounds an operation of a socket, and seldom fires.
    Timeout,
}

/// Timers.
pub trait TimeImpl: HandleImpl {
    /// Completes at an instant.
    type Sleep: SleepImpl;

    /// A timer that completes at `deadline`. It is not set before the first poll, or need not be.
    fn sleep_until(&self, deadline: Instant, use_: TimerUse) -> Self::Sleep;
}

/// Completes at an instant. It takes from the budget itself.
pub trait SleepImpl: Future<Output = ()> + Unpin {
    /// Whether the time has come.
    fn is_elapsed(&self) -> bool;

    /// Completes at `deadline` instead, also if it has completed already.
    fn reset(&mut self, deadline: Instant);
}

#[cfg(feature = "net")]
pub use net::*;

#[cfg(feature = "net")]
mod net {
    use std::net::SocketAddr;

    use super::{Context, Debug, HandleImpl, Poll, io};
    use crate::io::{AsyncRead, AsyncWrite};

    /// An option of a TCP socket that the caller opened.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[non_exhaustive]
    pub enum TcpOption {
        /// `SO_REUSEADDR`.
        ReuseAddress(bool),
        /// `SO_SNDBUF`.
        SendBufferSize(u32),
        /// `SO_RCVBUF`.
        RecvBufferSize(u32),
    }

    /// Sockets.
    pub trait NetImpl: HandleImpl {
        /// A TCP connection.
        type TcpStream: TcpStreamImpl;
        /// A listening TCP socket.
        type TcpListener: TcpListenerImpl<Stream = Self::TcpStream>;
        /// A UDP socket.
        type UdpSocket: UdpSocketImpl;
        /// A Unix-domain connection.
        #[cfg(unix)]
        type UnixStream: UnixStreamImpl;
        /// A Unix-domain listener.
        #[cfg(unix)]
        type UnixListener: UnixListenerImpl<Stream = Self::UnixStream>;

        /// Connects to `addr`.
        fn connect_tcp(&self, addr: SocketAddr) -> impl Future<Output = io::Result<Self::TcpStream>> + Send;

        /// Opens a socket for IPv4, or else for IPv6, which is neither bound nor connected.
        ///
        /// # Errors
        ///
        /// The system's error.
        fn open_tcp(v4: bool) -> io::Result<std::net::TcpStream>;

        /// Connects a socket that the caller opened, or one from [`open_tcp`](Self::open_tcp).
        fn connect_tcp_socket(
            &self,
            socket: std::net::TcpStream,
            addr: SocketAddr,
        ) -> impl Future<Output = io::Result<Self::TcpStream>> + Send;

        /// Takes over a connection of std's.
        ///
        /// # Errors
        ///
        /// The system's error.
        fn tcp_from_std(&self, stream: std::net::TcpStream) -> io::Result<Self::TcpStream>;

        /// Opens a socket, binds it to `addr`, with `SO_REUSEADDR` on unix, and listens.
        ///
        /// # Errors
        ///
        /// The system's error.
        fn listen_tcp(&self, addr: SocketAddr, reuse_port: bool, backlog: u32) -> io::Result<Self::TcpListener>;

        /// As [`listen_tcp`](Self::listen_tcp), with `TCP_NODELAY` on the listener. Linux, for one, hands it on to the connections.
        ///
        /// # Errors
        ///
        /// The system's error. `Unsupported` from a backend that does not have this.
        fn listen_tcp_nodelay(&self, addr: SocketAddr, reuse_port: bool, backlog: u32) -> io::Result<Self::TcpListener> {
            let _ = (addr, reuse_port, backlog);
            Err(io::ErrorKind::Unsupported.into())
        }

        /// Sets an option of a socket that the caller opened.
        ///
        /// # Errors
        ///
        /// The system's error.
        fn set_tcp_option(socket: &std::net::TcpStream, option: TcpOption) -> io::Result<()>;

        /// Takes over a socket of std's.
        ///
        /// # Errors
        ///
        /// The system's error.
        fn udp_from_std(&self, socket: std::net::UdpSocket) -> io::Result<Self::UdpSocket>;

        /// Connects to `addr`.
        #[cfg(unix)]
        fn connect_unix(&self, addr: &std::os::unix::net::SocketAddr) -> impl Future<Output = io::Result<Self::UnixStream>> + Send;

        /// Two streams connected to each other.
        ///
        /// # Errors
        ///
        /// The system's error.
        #[cfg(unix)]
        fn unix_pair(&self) -> io::Result<(Self::UnixStream, Self::UnixStream)>;

        /// Takes over a listener of std's.
        ///
        /// # Errors
        ///
        /// The system's error.
        #[cfg(unix)]
        fn unix_listener_from_std(&self, listener: std::os::unix::net::UnixListener) -> io::Result<Self::UnixListener>;
    }

    /// What gives the system's name of a socket away: std's `AsFd`, and `AsSocket` on Windows.
    #[cfg(unix)]
    pub trait System: std::os::fd::AsFd {}
    #[cfg(unix)]
    impl<T: std::os::fd::AsFd> System for T {}

    /// What gives the system's name of a socket away: std's `AsSocket`, and `AsFd` on unix.
    #[cfg(windows)]
    pub trait System: std::os::windows::io::AsSocket {}
    #[cfg(windows)]
    impl<T: std::os::windows::io::AsSocket> System for T {}

    /// A TCP connection. Dropping it closes the socket.
    #[allow(clippy::missing_errors_doc, reason = "always the system's error")]
    pub trait TcpStreamImpl: AsyncRead + AsyncWrite + System + Debug + Unpin {
        /// The connection as std's.
        fn into_std(self) -> io::Result<std::net::TcpStream>;
        /// This end's address.
        fn local_addr(&self) -> io::Result<SocketAddr>;
        /// The other end's address.
        fn peer_addr(&self) -> io::Result<SocketAddr>;
        /// Whether small writes are sent at once.
        fn nodelay(&self) -> io::Result<bool>;
        /// Sends small writes at once, or not.
        fn set_nodelay(&self, nodelay: bool) -> io::Result<()>;
    }

    /// A listening TCP socket.
    #[allow(clippy::missing_errors_doc, reason = "always the system's error")]
    pub trait TcpListenerImpl: System + Debug {
        /// A connection.
        type Stream;
        /// The next connection.
        fn accept(&self) -> impl Future<Output = io::Result<(Self::Stream, SocketAddr)>> + Send;
        /// As [`accept`](Self::accept), for code that polls: only the task that polled last is woken. Takes nothing from the budget.
        fn poll_accept(&self, cx: &mut Context<'_>) -> Poll<io::Result<(Self::Stream, SocketAddr)>>;
        /// The address it listens on.
        fn local_addr(&self) -> io::Result<SocketAddr>;
        /// How many hops its packets may take.
        fn ttl(&self) -> io::Result<u32>;
        /// Sets how many hops its packets may take.
        fn set_ttl(&self, ttl: u32) -> io::Result<()>;
    }

    /// Which way an operation goes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Direction {
        /// It receives.
        Read,
        /// It sends.
        Write,
    }

    /// A UDP socket.
    pub trait UdpSocketImpl: Debug {
        /// What an operation keeps between its polls. Dropping it ends the wait.
        type Waiting: Default + Send;

        /// The socket, which does not block.
        fn get_ref(&self) -> &std::net::UdpSocket;

        /// Ready once the system says that the socket is, asked anew at each wait. Only the task that polled last is woken.
        fn poll_readable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>>;

        /// As [`poll_readable`](Self::poll_readable), for writing.
        fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>>;

        /// Waits until the system says that the socket may be written to, asked anew.
        fn writable(&self) -> impl Future<Output = io::Result<()>> + Send;

        /// Tries `op`, and again each time the socket is ready, until its error is another than `WouldBlock`. Takes nothing from the budget.
        fn poll_op<R>(
            &self,
            direction: Direction,
            waiting: &mut Self::Waiting,
            cx: &mut Context<'_>,
            op: impl FnMut(&std::net::UdpSocket) -> io::Result<R>,
        ) -> Poll<io::Result<R>>;

        /// Receives into the free part of `buf`.
        ///
        /// # Errors
        ///
        /// The system's error.
        #[cfg(feature = "io-util")]
        fn recv_buf(socket: &std::net::UdpSocket, buf: &mut impl bytes::BufMut) -> io::Result<usize>;

        /// Receives into the free part of `buf`, and tells who sent it.
        ///
        /// # Errors
        ///
        /// The system's error.
        #[cfg(feature = "io-util")]
        fn recv_buf_from(socket: &std::net::UdpSocket, buf: &mut impl bytes::BufMut) -> io::Result<(usize, SocketAddr)>;
    }

    /// Who is at the other end of a Unix-domain connection.
    #[cfg(unix)]
    #[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
    pub struct Credentials {
        /// The user.
        pub uid: u32,
        /// The group.
        pub gid: u32,
        /// The process, where the system tells.
        pub pid: Option<i32>,
    }

    /// A Unix-domain connection. Dropping it closes the socket.
    #[cfg(unix)]
    #[allow(clippy::missing_errors_doc, reason = "always the system's error")]
    pub trait UnixStreamImpl: AsyncRead + AsyncWrite + System + Debug + Unpin {
        /// This end's address.
        fn local_addr(&self) -> io::Result<std::os::unix::net::SocketAddr>;
        /// The other end's address.
        fn peer_addr(&self) -> io::Result<std::os::unix::net::SocketAddr>;
        /// Who is at the other end.
        fn peer_cred(&self) -> io::Result<Credentials>;
    }

    /// A Unix-domain listener.
    #[cfg(unix)]
    #[allow(clippy::missing_errors_doc, reason = "always the system's error")]
    pub trait UnixListenerImpl: System + Debug {
        /// A connection.
        type Stream;
        /// The next connection.
        fn accept(&self) -> impl Future<Output = io::Result<(Self::Stream, std::os::unix::net::SocketAddr)>> + Send;
        /// As [`accept`](Self::accept), for code that polls: only the task that polled last is woken. Takes nothing from the budget.
        fn poll_accept(&self, cx: &mut Context<'_>) -> Poll<io::Result<(Self::Stream, std::os::unix::net::SocketAddr)>>;
        /// The address it listens on.
        fn local_addr(&self) -> io::Result<std::os::unix::net::SocketAddr>;
    }
}
