//! Sockets with tokio's names, on the runtime's.

#![forbid(unsafe_code)]

mod addr;
mod tcp;
mod udp;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

pub use addr::{ToSocketAddrs, lookup_host};
pub use tcp::{TcpListener, TcpSocket, TcpStream};
pub use udp::UdpSocket;
#[cfg(unix)]
pub use unix::{UnixListener, UnixStream};

/// `AsyncRead` and `AsyncWrite` of a stream that wraps one of the runtime's.
macro_rules! stream_io {
    ($name:ident) => {
        impl<B: NetImpl> crate::io::AsyncRead for $name<B> {
            fn poll_read(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &mut crate::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.0).poll_read(cx, buf)
            }
        }

        impl<B: NetImpl> crate::io::AsyncWrite for $name<B> {
            fn poll_write(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &[u8],
            ) -> std::task::Poll<std::io::Result<usize>> {
                std::pin::Pin::new(&mut self.0).poll_write(cx, buf)
            }

            fn poll_write_vectored(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                bufs: &[std::io::IoSlice<'_>],
            ) -> std::task::Poll<std::io::Result<usize>> {
                std::pin::Pin::new(&mut self.0).poll_write_vectored(cx, bufs)
            }

            fn is_write_vectored(&self) -> bool {
                self.0.is_write_vectored()
            }

            fn poll_flush(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.0).poll_flush(cx)
            }

            fn poll_shutdown(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.0).poll_shutdown(cx)
            }
        }
    };
}
use stream_io;

/// The system's name of a socket that wraps one of the runtime's.
macro_rules! system {
    ($name:ident) => {
        #[cfg(unix)]
        impl<B: NetImpl> std::os::fd::AsFd for $name<B> {
            fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
                self.0.as_fd()
            }
        }

        #[cfg(unix)]
        impl<B: NetImpl> std::os::fd::AsRawFd for $name<B> {
            fn as_raw_fd(&self) -> std::os::fd::RawFd {
                std::os::fd::AsRawFd::as_raw_fd(&std::os::fd::AsFd::as_fd(self))
            }
        }

        #[cfg(windows)]
        impl<B: NetImpl> std::os::windows::io::AsSocket for $name<B> {
            fn as_socket(&self) -> std::os::windows::io::BorrowedSocket<'_> {
                self.0.as_socket()
            }
        }

        #[cfg(windows)]
        impl<B: NetImpl> std::os::windows::io::AsRawSocket for $name<B> {
            fn as_raw_socket(&self) -> std::os::windows::io::RawSocket {
                std::os::windows::io::AsRawSocket::as_raw_socket(&std::os::windows::io::AsSocket::as_socket(self))
            }
        }
    };
}
use system;

/// Std's own error for an empty list of addresses, which does not allocate.
fn no_address() -> std::io::Error {
    match std::net::TcpStream::connect(&[] as &[std::net::SocketAddr]) {
        Err(error) => error,
        Ok(_) => std::io::ErrorKind::InvalidInput.into(),
    }
}
