//! UDP.

use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};

use super::addr::{ToSocketAddrs, resolve};
use super::no_address;
use crate::backend::{Direction, NetImpl, UdpSocketImpl};
use crate::io::{Interest, ReadBuf};
use crate::task::coop::poll_proceed;

/// A UDP socket.
#[derive(Debug)]
pub struct UdpSocket<B: NetImpl> {
    socket: B::UdpSocket,
    readable: Flag,
    writable: Flag,
}

/// tokio's readiness is a state: ready until an operation says that it would block. the runtime's is an event, so the state is kept here.
///
/// Clearing it cannot lose an event: the next wait asks the system again, which answers with the state of that moment.
#[derive(Debug)]
struct Flag(AtomicBool);

impl Flag {
    fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn set(&self, ready: bool) {
        self.0.store(ready, Ordering::Release);
    }
}

impl<B: NetImpl> UdpSocket<B> {
    /// A socket at the first address that can be had.
    ///
    /// # Errors
    ///
    /// The error of the last address, `InvalidInput` if there is none.
    pub async fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let mut last = None;
        for addr in resolve::<B, _>(&addr).await? {
            match std::net::UdpSocket::bind(addr) {
                Ok(socket) => return Self::from_std(socket),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(no_address))
    }

    /// Takes over a socket of std's.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn from_std(socket: std::net::UdpSocket) -> io::Result<Self> {
        let socket = crate::current::<B>().udp_from_std(socket)?;
        // Taken for ready until an operation says no, since operations are tried first.
        Ok(Self { socket, readable: Flag(AtomicBool::new(true)), writable: Flag(AtomicBool::new(true)) })
    }

    /// This end's address.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.get_ref().local_addr()
    }

    /// The address it is connected to.
    ///
    /// # Errors
    ///
    /// The system's error, for a socket that is not connected.
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        self.socket.get_ref().peer_addr()
    }

    /// Sends to and receives from one address only, from now on.
    ///
    /// # Errors
    ///
    /// The error of the last address, `InvalidInput` if there is none.
    pub async fn connect<A: ToSocketAddrs>(&self, addr: A) -> io::Result<()> {
        let mut last = None;
        for addr in resolve::<B, _>(&addr).await? {
            match self.socket.get_ref().connect(addr) {
                Ok(()) => return Ok(()),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(no_address))
    }

    /// Sends a datagram to the address the socket is connected to.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn send(&self, buf: &[u8]) -> io::Result<usize> {
        self.wait_for(Interest::WRITABLE, |socket| socket.send(buf)).await
    }

    /// Sends a datagram to `target`, the first of its addresses.
    ///
    /// # Errors
    ///
    /// The system's error, `InvalidInput` without an address.
    pub async fn send_to<A: ToSocketAddrs>(&self, buf: &[u8], target: A) -> io::Result<usize> {
        let Some(target) = resolve::<B, _>(&target).await?.into_iter().next() else {
            return Err(no_address());
        };
        self.wait_for(Interest::WRITABLE, |socket| socket.send_to(buf, target)).await
    }

    /// Receives a datagram from the address the socket is connected to. What does not fit is lost.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.wait_for(Interest::READABLE, |socket| socket.recv(buf)).await
    }

    /// Receives a datagram, and who sent it. What does not fit is lost.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        self.wait_for(Interest::READABLE, |socket| socket.recv_from(buf)).await
    }

    /// As [`recv`](Self::recv), into the free part of `buf`.
    ///
    /// # Errors
    ///
    /// The system's error.
    #[cfg(feature = "io-util")]
    pub async fn recv_buf<T: bytes::BufMut>(&self, buf: &mut T) -> io::Result<usize> {
        self.wait_for(Interest::READABLE, |socket| B::UdpSocket::recv_buf(socket, buf)).await
    }

    /// As [`recv_from`](Self::recv_from), into the free part of `buf`.
    ///
    /// # Errors
    ///
    /// The system's error.
    #[cfg(feature = "io-util")]
    pub async fn recv_buf_from<T: bytes::BufMut>(&self, buf: &mut T) -> io::Result<(usize, SocketAddr)> {
        self.wait_for(Interest::READABLE, |socket| B::UdpSocket::recv_buf_from(socket, buf)).await
    }

    /// Receives a datagram into the free part of `buf`, and tells who sent it. What does not fit is lost. Only the task that polled last is woken.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn poll_recv_from(&self, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<SocketAddr>> {
        let coop = ready!(poll_proceed(cx));
        loop {
            match self.clearing(Interest::READABLE, self.socket.get_ref().recv_from(buf.initialize_unfilled())) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => ready!(self.socket.poll_readable(cx))?,
                result => {
                    coop.made_progress();
                    let (count, sender) = result?;
                    buf.advance(count);
                    return Poll::Ready(Ok(sender));
                }
            }
        }
    }

    /// Sends a datagram to `target`. Only the task that polled last is woken.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn poll_send_to(&self, cx: &mut Context<'_>, buf: &[u8], target: SocketAddr) -> Poll<io::Result<usize>> {
        let coop = ready!(poll_proceed(cx));
        loop {
            match self.clearing(Interest::WRITABLE, self.socket.get_ref().send_to(buf, target)) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => ready!(self.socket.poll_writable(cx))?,
                result => {
                    coop.made_progress();
                    return Poll::Ready(result);
                }
            }
        }
    }

    /// Waits until the socket may be written to.
    ///
    /// # Errors
    ///
    /// If the runtime has shut down.
    pub async fn writable(&self) -> io::Result<()> {
        if !self.writable.is_set() {
            self.socket.writable().await?;
            self.writable.set(true);
        }
        Ok(())
    }

    /// Ready once the socket may be read from. Only the task that polled last is woken.
    ///
    /// # Errors
    ///
    /// If the runtime has shut down.
    pub fn poll_recv_ready(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let coop = ready!(poll_proceed(cx));
        if !self.readable.is_set() {
            ready!(self.socket.poll_readable(cx))?;
            self.readable.set(true);
        }
        coop.made_progress();
        Poll::Ready(Ok(()))
    }

    /// Runs an operation of the caller's on the socket, if it is ready for it. `WouldBlock` from the operation ends the readiness.
    ///
    /// # Errors
    ///
    /// `WouldBlock` if the socket is not ready, or the error of `f`.
    pub fn try_io<R>(&self, interest: Interest, f: impl FnOnce() -> io::Result<R>) -> io::Result<R> {
        let ready = interest.is_readable() && self.readable.is_set() || interest.is_writable() && self.writable.is_set();
        if !ready {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.clearing(interest, f())
    }

    fn clearing<R>(&self, interest: Interest, result: io::Result<R>) -> io::Result<R> {
        if result.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock) {
            if interest.is_readable() {
                self.readable.set(false);
            }
            if interest.is_writable() {
                self.writable.set(false);
            }
        }
        result
    }

    /// Tries `op`, and again after each time the socket may be ready, as smol does: the operation comes first.
    async fn wait_for<R>(&self, interest: Interest, mut op: impl FnMut(&std::net::UdpSocket) -> io::Result<R>) -> io::Result<R> {
        let mut waiting = <B::UdpSocket as UdpSocketImpl>::Waiting::default();
        let direction = if interest.is_readable() { Direction::Read } else { Direction::Write };
        std::future::poll_fn(move |cx| {
            let coop = ready!(poll_proceed(cx));
            let op = |socket: &std::net::UdpSocket| self.clearing(interest, op(socket));
            let result = ready!(self.socket.poll_op(direction, &mut waiting, cx, op));
            coop.made_progress();
            Poll::Ready(result)
        })
        .await
    }
}

#[cfg(unix)]
impl<B: NetImpl> std::os::fd::AsFd for UdpSocket<B> {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.socket.get_ref().as_fd()
    }
}

#[cfg(windows)]
impl<B: NetImpl> std::os::windows::io::AsSocket for UdpSocket<B> {
    fn as_socket(&self) -> std::os::windows::io::BorrowedSocket<'_> {
        self.socket.get_ref().as_socket()
    }
}
