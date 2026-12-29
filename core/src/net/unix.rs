//! Unix-domain sockets.

use std::fmt;
use std::io;
use std::path::Path;
use std::task::{Context, Poll, ready};

use crate::backend::{Credentials, NetImpl, UnixListenerImpl, UnixStreamImpl};
use crate::task::coop::poll_proceed;

/// An address: a path, or none.
#[derive(Clone)]
pub struct SocketAddr(std::os::unix::net::SocketAddr);

impl SocketAddr {
    /// Whether it has no name.
    pub fn is_unnamed(&self) -> bool {
        self.0.is_unnamed()
    }

    /// Its path, if it has one.
    pub fn as_pathname(&self) -> Option<&Path> {
        self.0.as_pathname()
    }
}

impl fmt::Debug for SocketAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<std::os::unix::net::SocketAddr> for SocketAddr {
    fn from(addr: std::os::unix::net::SocketAddr) -> Self {
        Self(addr)
    }
}

impl From<SocketAddr> for std::os::unix::net::SocketAddr {
    fn from(addr: SocketAddr) -> Self {
        addr.0
    }
}

fn address(path: &Path) -> io::Result<SocketAddr> {
    #[cfg(target_os = "android")]
    use std::os::android::net::SocketAddrExt;
    #[cfg(target_os = "linux")]
    use std::os::linux::net::SocketAddrExt;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Some(name) = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).strip_prefix(b"\0") {
        return std::os::unix::net::SocketAddr::from_abstract_name(name).map(SocketAddr);
    }
    std::os::unix::net::SocketAddr::from_pathname(path).map(SocketAddr)
}

/// Who is at the other end.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub struct UCred(Credentials);

impl UCred {
    /// The user.
    pub fn uid(&self) -> u32 {
        self.0.uid
    }

    /// The group.
    pub fn gid(&self) -> u32 {
        self.0.gid
    }

    /// The process, where the system tells.
    pub fn pid(&self) -> Option<i32> {
        self.0.pid
    }
}

/// A Unix-domain connection.
pub struct UnixStream<B: NetImpl>(B::UnixStream);

super::stream_io!(UnixStream);
super::system!(UnixStream);
super::system!(UnixListener);

impl<B: NetImpl> UnixStream<B> {
    /// Connects to the listener at `path`. On Linux one that begins with a zero byte is an abstract name.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn connect<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let addr = address(path.as_ref())?;
        Self::connect_addr(&addr).await
    }

    /// Connects to `addr`.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn connect_addr(addr: &SocketAddr) -> io::Result<Self> {
        crate::current::<B>().connect_unix(&addr.0).await.map(Self)
    }

    /// Two streams connected to each other.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn pair() -> io::Result<(Self, Self)> {
        crate::current::<B>().unix_pair().map(|(left, right)| (Self(left), Self(right)))
    }

    /// This end's address.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr().map(SocketAddr)
    }

    /// The other end's address.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        self.0.peer_addr().map(SocketAddr)
    }

    /// Who is at the other end.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn peer_cred(&self) -> io::Result<UCred> {
        self.0.peer_cred().map(UCred)
    }
}

impl<B: NetImpl> fmt::Debug for UnixStream<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A Unix-domain listener.
#[derive(Debug)]
pub struct UnixListener<B: NetImpl>(B::UnixListener);

impl<B: NetImpl> UnixListener<B> {
    /// Listens at `path`. On Linux one that begins with a zero byte is an abstract name.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn bind<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        Self::bind_addr(&address(path.as_ref())?)
    }

    /// Listens on `addr`.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn bind_addr(addr: &SocketAddr) -> io::Result<Self> {
        let listener = std::os::unix::net::UnixListener::bind_addr(&addr.0)?;
        crate::current::<B>().unix_listener_from_std(listener).map(Self)
    }

    /// The next connection.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn accept(&self) -> io::Result<(UnixStream<B>, SocketAddr)> {
        self.0.accept().await.map(|(stream, peer)| (UnixStream(stream), SocketAddr(peer)))
    }

    /// As [`accept`](Self::accept), for code that polls: only the task that polled last is woken.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn poll_accept(&self, cx: &mut Context<'_>) -> Poll<io::Result<(UnixStream<B>, SocketAddr)>> {
        let coop = ready!(poll_proceed(cx));
        let result = ready!(self.0.poll_accept(cx));
        coop.made_progress();
        let (stream, peer) = result?;
        Poll::Ready(Ok((UnixStream(stream), SocketAddr(peer))))
    }

    /// The address it listens on.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr().map(SocketAddr)
    }
}
