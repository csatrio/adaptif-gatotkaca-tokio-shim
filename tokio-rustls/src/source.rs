//! What a TLS library implements to be the one beneath the streams of this crate.
//!
//! [`Rustls`] is the default everywhere, so whoever uses rustls writes nothing of this. Another library implements [`Session`] for its
//! connections, which do no I/O of their own, and [`ClientSource`], [`ServerSource`] or both for a type that stands for it:
//!
//! ```ignore
//! let connector = TlsConnector::<MyTls>::with_config(config);
//! let stream: client::TlsStream<TcpStream, MyConnection> = connector.connect(name, tcp).await?;
//! ```
//!
//! rustls itself is pluggable twice more: its cryptography by a `CryptoProvider` in the config, and the whole crate by a patch of cargo's.

#![warn(missing_docs, clippy::all)]

use std::io::{self, BufRead as _, Read, Write};
use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection};

/// A TLS connection without I/O: it takes and gives what goes over the wire, and holds what is not read or sent yet.
pub trait Session {
    /// Reads once from `wire` what the peer sent. Zero is its end.
    ///
    /// # Errors
    ///
    /// The error of `wire`, `WouldBlock` included.
    fn read_tls(&mut self, wire: &mut dyn Read) -> io::Result<usize>;

    /// Looks at what [`read_tls`](Self::read_tls) brought: the handshake goes on, or there is plaintext.
    ///
    /// # Errors
    ///
    /// `InvalidData` if the peer broke the protocol or is not trusted. An alert that tells it may then wait to be written.
    fn process_new_packets(&mut self) -> io::Result<()>;

    /// Writes once to `wire` of what waits for the peer.
    ///
    /// # Errors
    ///
    /// The error of `wire`, `WouldBlock` included.
    fn write_tls(&mut self, wire: &mut dyn Write) -> io::Result<usize>;

    /// Whether it can go on only with more from the peer. `false` while there is plaintext to read.
    fn wants_read(&self) -> bool;

    /// Whether something waits to be written to the peer.
    fn wants_write(&self) -> bool;

    /// Whether the handshake is not over.
    fn is_handshaking(&self) -> bool;

    /// Plaintext that was received. Empty: the peer has closed the connection in order.
    ///
    /// # Errors
    ///
    /// `WouldBlock` if there is none yet, `UnexpectedEof` if the peer went without closing.
    fn plaintext(&mut self) -> io::Result<&[u8]>;

    /// Takes `amount` bytes of [`plaintext`](Self::plaintext) away.
    fn consume(&mut self, amount: usize);

    /// Encrypts plaintext for the peer, as much as fits its buffer.
    ///
    /// # Errors
    ///
    /// The library's.
    fn write(&mut self, plaintext: &[u8]) -> io::Result<usize>;

    /// As [`write`](Self::write), from several buffers.
    ///
    /// # Errors
    ///
    /// The library's.
    fn write_vectored(&mut self, plaintext: &[io::IoSlice<'_>]) -> io::Result<usize> {
        self.write(plaintext.iter().find(|part| !part.is_empty()).map_or(&[], |part| part))
    }

    /// Ends the record that is being filled, if the library puts writes together.
    ///
    /// # Errors
    ///
    /// The library's.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    /// Tells the peer that no more will come.
    fn send_close_notify(&mut self);

    /// Whether data may be sent before the handshake is over (`TlsConnector::early_data`).
    fn has_early_data(&mut self) -> bool {
        false
    }

    /// Sends some before the handshake is over. `None` if it may not, or no longer.
    fn write_early_data(&mut self, _plaintext: &[u8]) -> Option<io::Result<usize>> {
        None
    }

    /// Whether the peer took the early data. If not, it is sent again.
    fn is_early_data_accepted(&self) -> bool {
        false
    }
}

/// Makes the client's end of connections.
pub trait ClientSource {
    /// Its settings.
    type Config;
    /// Whom to connect to.
    type ServerName;
    /// The connection.
    type Session: Session;

    /// A connection to `name`, before its first byte. `alpn` goes before the protocols of `config`.
    ///
    /// # Errors
    ///
    /// The library's.
    fn connect(config: &Arc<Self::Config>, name: Self::ServerName, alpn: Option<Vec<Vec<u8>>>) -> io::Result<Self::Session>;
}

/// Makes the server's end of connections.
pub trait ServerSource {
    /// Its settings.
    type Config;
    /// The connection.
    type Session: Session;

    /// A connection, before its first byte.
    ///
    /// # Errors
    ///
    /// The library's.
    fn accept(config: &Arc<Self::Config>) -> io::Result<Self::Session>;
}

/// rustls, with the crypto provider of its config.
#[derive(Debug, Clone, Copy)]
pub enum Rustls {}

impl ClientSource for Rustls {
    type Config = ClientConfig;
    type ServerName = ServerName<'static>;
    type Session = ClientConnection;

    fn connect(config: &Arc<ClientConfig>, name: ServerName<'static>, alpn: Option<Vec<Vec<u8>>>) -> io::Result<ClientConnection> {
        let alpn = alpn.unwrap_or_else(|| config.alpn_protocols.clone());
        ClientConnection::new_with_alpn(config.clone(), name, alpn).map_err(io::Error::other)
    }
}

impl ServerSource for Rustls {
    type Config = ServerConfig;
    type Session = ServerConnection;

    fn accept(config: &Arc<ServerConfig>) -> io::Result<ServerConnection> {
        ServerConnection::new(config.clone()).map_err(io::Error::other)
    }
}

macro_rules! rustls_session {
    ($connection:ty $(, $early_data:item)*) => {
        impl Session for $connection {
            #[inline]
            fn read_tls(&mut self, mut wire: &mut dyn Read) -> io::Result<usize> {
                (**self).read_tls(&mut wire)
            }

            #[inline]
            fn process_new_packets(&mut self) -> io::Result<()> {
                match (**self).process_new_packets() {
                    Ok(_) => Ok(()),
                    Err(error) => Err(io::Error::new(io::ErrorKind::InvalidData, error)),
                }
            }

            #[inline]
            fn write_tls(&mut self, mut wire: &mut dyn Write) -> io::Result<usize> {
                (**self).write_tls(&mut wire)
            }

            #[inline]
            fn wants_read(&self) -> bool {
                (**self).wants_read()
            }

            #[inline]
            fn wants_write(&self) -> bool {
                (**self).wants_write()
            }

            #[inline]
            fn is_handshaking(&self) -> bool {
                (**self).is_handshaking()
            }

            #[inline]
            fn plaintext(&mut self) -> io::Result<&[u8]> {
                self.reader().into_first_chunk()
            }

            #[inline]
            fn consume(&mut self, amount: usize) {
                self.reader().consume(amount);
            }

            #[inline]
            fn write(&mut self, plaintext: &[u8]) -> io::Result<usize> {
                self.writer().write(plaintext)
            }

            #[inline]
            fn write_vectored(&mut self, plaintext: &[io::IoSlice<'_>]) -> io::Result<usize> {
                self.writer().write_vectored(plaintext)
            }

            #[inline]
            fn flush(&mut self) -> io::Result<()> {
                self.writer().flush()
            }

            #[inline]
            fn send_close_notify(&mut self) {
                (**self).send_close_notify();
            }

            $($early_data)*
        }
    };
}
rustls_session!(ServerConnection);
rustls_session!(
    ClientConnection,
    fn has_early_data(&mut self) -> bool {
        self.early_data().is_some()
    },
    fn write_early_data(&mut self, plaintext: &[u8]) -> Option<io::Result<usize>> {
        self.early_data().map(|mut early_data| early_data.write(plaintext))
    },
    fn is_early_data_accepted(&self) -> bool {
        ClientConnection::is_early_data_accepted(self)
    }
);
