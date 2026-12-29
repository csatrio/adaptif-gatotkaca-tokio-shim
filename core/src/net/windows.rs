//! Named pipes, which are not here. `reqwest` and `hyper-util` name the client's types whenever they are built for Windows.

/// The client's end of a named pipe.
pub mod named_pipe {
    use std::ffi::OsStr;
    use std::io;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    use crate::io::{AsyncRead, AsyncWrite, ReadBuf};

    /// A connection to a named pipe. It has no value: [`ClientOptions::open`] always fails.
    #[derive(Debug)]
    pub enum NamedPipeClient {}

    /// How to open a named pipe.
    #[derive(Debug, Clone, Default)]
    pub struct ClientOptions(());

    impl ClientOptions {
        /// The defaults.
        pub fn new() -> Self {
            Self::default()
        }

        /// Cannot open a pipe.
        ///
        /// # Errors
        ///
        /// Always `Unsupported`: there are no named pipes here.
        pub fn open(&self, _: impl AsRef<OsStr>) -> io::Result<NamedPipeClient> {
            Err(io::Error::new(io::ErrorKind::Unsupported, "the tokio shim has no named pipes"))
        }
    }

    impl AsyncRead for NamedPipeClient {
        fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, _: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
            match *self {}
        }
    }

    impl AsyncWrite for NamedPipeClient {
        fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
            match *self {}
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            match *self {}
        }

        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            match *self {}
        }
    }
}
