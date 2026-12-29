//! TCP.

use std::fmt;
use std::io;
use std::marker::PhantomData;
use std::net::SocketAddr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::addr::{ToSocketAddrs, resolve};
use super::no_address;
#[cfg(any(unix, windows))]
use crate::backend::TcpOption;
use crate::backend::{NetImpl, TcpListenerImpl, TcpStreamImpl};

/// A TCP connection.
pub struct TcpStream<B: NetImpl>(B::TcpStream);

super::stream_io!(TcpStream);

impl<B: NetImpl> TcpStream<B> {
    /// Connects to the first address that answers.
    ///
    /// # Errors
    ///
    /// The error of the last address, `InvalidInput` if there is none.
    pub async fn connect<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let addrs = resolve::<B>(&addr).await?;
        let handle = crate::current::<B>();
        let mut last = None;
        for addr in addrs {
            match handle.connect_tcp(addr).await {
                Ok(stream) => return Ok(Self(stream)),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(no_address))
    }

    /// Takes over a connection of std's.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn from_std(stream: std::net::TcpStream) -> io::Result<Self> {
        crate::current::<B>().tcp_from_std(stream).map(Self)
    }

    /// The connection as std's. It stays non-blocking.
    ///
    /// # Errors
    ///
    /// The runtime's.
    pub fn into_std(self) -> io::Result<std::net::TcpStream> {
        self.0.into_std()
    }

    /// This end's address.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }

    /// The other end's address.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        self.0.peer_addr()
    }

    /// Whether small writes are sent at once.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn nodelay(&self) -> io::Result<bool> {
        self.0.nodelay()
    }

    /// Sends small writes at once, or not.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn set_nodelay(&self, nodelay: bool) -> io::Result<()> {
        self.0.set_nodelay(nodelay)
    }
}

impl<B: NetImpl> fmt::Debug for TcpStream<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A listening socket. From [`TcpSocket::listen`].
#[derive(Debug)]
pub struct TcpListener<B: NetImpl>(B::TcpListener);

impl<B: NetImpl> TcpListener<B> {
    /// The next connection.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn accept(&self) -> io::Result<(TcpStream<B>, SocketAddr)> {
        self.0.accept().await.map(|(stream, peer)| (TcpStream(stream), peer))
    }

    /// The address it listens on.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

/// A socket that is neither listening nor connected yet.
///
/// std has no such thing, so one from [`new_v4`](Self::new_v4) collects its options, and [`listen`](Self::listen) opens, binds and listens:
/// an address that is taken is an error there, where tokio's is one of [`bind`](Self::bind). One that the caller opened, from
/// [`from_std_stream`](Self::from_std_stream), can only be given options and connected.
#[derive(Debug)]
pub struct TcpSocket<B>(Kind, PhantomData<fn() -> B>);

#[derive(Debug)]
enum Kind {
    New {
        v4: bool,
        options: Mutex<Options>,
    },
    #[cfg(any(unix, windows))]
    Opened(std::net::TcpStream),
}

#[derive(Debug, Clone, Copy, Default)]
struct Options {
    addr: Option<SocketAddr>,
    reuse_addr: bool,
    reuse_port: bool,
}

fn unsupported<T>(why: &'static str) -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::Unsupported, why))
}

#[cfg(any(unix, windows))]
const OPENED: &str = "a socket from `from_std_stream` can only be connected: bind it before";

impl<B: NetImpl> TcpSocket<B> {
    /// For IPv4.
    ///
    /// # Errors
    ///
    /// None here.
    pub fn new_v4() -> io::Result<Self> {
        Ok(Self(Kind::New { v4: true, options: Mutex::default() }, PhantomData))
    }

    /// For IPv6.
    ///
    /// # Errors
    ///
    /// None here.
    pub fn new_v6() -> io::Result<Self> {
        Ok(Self(Kind::New { v4: false, options: Mutex::default() }, PhantomData))
    }

    /// For a socket that the caller opened, and that is not connected.
    #[cfg(any(unix, windows))]
    pub fn from_std_stream(std_stream: std::net::TcpStream) -> Self {
        Self(Kind::Opened(std_stream), PhantomData)
    }

    /// Whether to listen, or to bind the socket, although old connections of the address linger.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn set_reuseaddr(&self, reuseaddr: bool) -> io::Result<()> {
        match &self.0 {
            Kind::New { options, .. } => lock(options).reuse_addr = reuseaddr,
            #[cfg(any(unix, windows))]
            Kind::Opened(socket) => B::set_tcp_option(socket, TcpOption::ReuseAddress(reuseaddr))?,
        }
        Ok(())
    }

    /// Whether several sockets may listen on the address.
    ///
    /// # Errors
    ///
    /// `Unsupported` for a socket that the caller opened.
    #[cfg(unix)]
    pub fn set_reuseport(&self, reuseport: bool) -> io::Result<()> {
        match &self.0 {
            Kind::New { options, .. } => lock(options).reuse_port = reuseport,
            Kind::Opened(_) => return unsupported(OPENED),
        }
        Ok(())
    }

    /// The size of the system's buffer for what is sent.
    ///
    /// # Errors
    ///
    /// The system's error. `Unsupported` for a socket that the caller did not open.
    #[cfg(any(unix, windows))]
    pub fn set_send_buffer_size(&self, size: u32) -> io::Result<()> {
        self.set_opened(TcpOption::SendBufferSize(size))
    }

    /// The size of the system's buffer for what is received.
    ///
    /// # Errors
    ///
    /// The system's error. `Unsupported` for a socket that the caller did not open.
    #[cfg(any(unix, windows))]
    pub fn set_recv_buffer_size(&self, size: u32) -> io::Result<()> {
        self.set_opened(TcpOption::RecvBufferSize(size))
    }

    #[cfg(any(unix, windows))]
    fn set_opened(&self, option: TcpOption) -> io::Result<()> {
        match &self.0 {
            Kind::New { .. } => unsupported("only a socket from `from_std_stream` has buffer sizes"),
            Kind::Opened(socket) => B::set_tcp_option(socket, option),
        }
    }

    /// Chooses the address.
    ///
    /// # Errors
    ///
    /// `InvalidInput` for an address of the other family, or a second one. `Unsupported` for a socket that the caller opened.
    pub fn bind(&self, addr: SocketAddr) -> io::Result<()> {
        let (v4, mut options) = match &self.0 {
            Kind::New { v4, options } => (*v4, lock(options)),
            #[cfg(any(unix, windows))]
            Kind::Opened(_) => return unsupported(OPENED),
        };
        if addr.is_ipv4() != v4 || options.addr.is_some() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        options.addr = Some(addr);
        Ok(())
    }

    /// Connects a socket that the caller opened.
    ///
    /// # Errors
    ///
    /// The system's error. `Unsupported` for a socket that the caller did not open: use [`TcpStream::connect`].
    #[cfg(any(unix, windows))]
    pub async fn connect(self, addr: SocketAddr) -> io::Result<TcpStream<B>> {
        match self.0 {
            Kind::New { .. } => unsupported("only a socket from `from_std_stream` can be connected: use `TcpStream::connect`"),
            Kind::Opened(socket) => crate::current::<B>().connect_tcp_socket(socket, addr).await.map(TcpStream),
        }
    }

    /// Opens the socket and listens. `backlog` connections may wait to be accepted.
    ///
    /// # Errors
    ///
    /// The system's error. `Unsupported` for a socket that the caller opened, without an address, or on unix without
    /// [`set_reuseaddr`](Self::set_reuseaddr): the listeners here always have it there, as std's.
    pub fn listen(self, backlog: u32) -> io::Result<TcpListener<B>> {
        let Options { addr, reuse_addr, reuse_port } = match &self.0 {
            Kind::New { options, .. } => *lock(options),
            #[cfg(any(unix, windows))]
            Kind::Opened(_) => return unsupported(OPENED),
        };
        let Some(addr) = addr else {
            return unsupported("the socket has no address: call `bind` first");
        };
        if reuse_addr != cfg!(unix) {
            return unsupported("SO_REUSEADDR is on for every listener on unix, and off elsewhere");
        }
        crate::current::<B>().listen_tcp(addr, reuse_port, backlog).map(TcpListener)
    }
}

fn lock(options: &Mutex<Options>) -> MutexGuard<'_, Options> {
    options.lock().unwrap_or_else(PoisonError::into_inner)
}
