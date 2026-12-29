//! Files, for reading: what a request with a file as its body needs. std's calls, on the blocking pool.

#![forbid(unsafe_code)]

use std::fmt;
use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use crate::backend::FsImpl;
use crate::io::{AsyncRead, ReadBuf};
use crate::task::coop::poll_proceed;
use crate::task::output_of;

/// The most that one call reads, as in tokio.
const MAX_READ: usize = 2 * 1024 * 1024;

/// An open file.
pub struct File<B: FsImpl> {
    std: Arc<std::fs::File>,
    state: State<B>,
}

enum State<B: FsImpl> {
    /// Bytes read and not handed out yet, from the index on.
    Idle(Vec<u8>, usize),
    /// A read is running, or was when its future was dropped: its bytes go to the next one.
    Reading(B::JoinHandle<io::Result<Vec<u8>>>),
}

async fn blocking<B: FsImpl, T: Send + 'static>(work: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
    output_of(crate::current::<B>().spawn_blocking(work).await)
}

impl<B: FsImpl> File<B> {
    /// Opens a file to read it.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    pub async fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_owned();
        blocking::<B, _>(|| std::fs::File::open(path)).await.map(Self::from_std)
    }

    /// Takes over a file of std's.
    pub fn from_std(std: std::fs::File) -> Self {
        Self { std: Arc::new(std), state: State::Idle(Vec::new(), 0) }
    }

    /// Its size, times and permissions.
    ///
    /// # Errors
    ///
    /// The system's error.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    pub async fn metadata(&self) -> io::Result<Metadata> {
        let std = self.std.clone();
        blocking::<B, _>(move || std.metadata()).await
    }
}

impl<B: FsImpl> From<std::fs::File> for File<B> {
    fn from(std: std::fs::File) -> Self {
        Self::from_std(std)
    }
}

impl<B: FsImpl> AsyncRead for File<B> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let coop = ready!(poll_proceed(cx));
        let mut finished = false;
        loop {
            match &mut this.state {
                State::Idle(bytes, from) => {
                    let left = &bytes[*from..];
                    // After a read that found nothing the file has ended.
                    if !left.is_empty() || finished || buf.remaining() == 0 {
                        let count = left.len().min(buf.remaining());
                        buf.put_slice(&left[..count]);
                        *from += count;
                        coop.made_progress();
                        return Poll::Ready(Ok(()));
                    }
                    let mut bytes = std::mem::take(bytes);
                    let (std, size) = (this.std.clone(), buf.remaining().min(MAX_READ));
                    this.state = State::Reading(crate::current::<B>().spawn_blocking(move || {
                        bytes.clear();
                        bytes.reserve(size);
                        loop {
                            // It may have more room, from a longer read before.
                            match B::read_spare(&std, &mut bytes, size) {
                                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                                result => break result.map(|_| bytes),
                            }
                        }
                    }));
                }
                State::Reading(read) => {
                    let result = output_of(ready!(Pin::new(read).poll(cx)));
                    this.state = State::Idle(Vec::new(), 0);
                    match result {
                        Ok(bytes) => this.state = State::Idle(bytes, 0),
                        Err(error) => {
                            coop.made_progress();
                            return Poll::Ready(Err(error));
                        }
                    }
                    finished = true;
                }
            }
        }
    }
}

impl<B: FsImpl> fmt::Debug for File<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File").field("std", &self.std).finish_non_exhaustive()
    }
}
