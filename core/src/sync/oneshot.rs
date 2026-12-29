//! A channel for one value.

#![forbid(unsafe_code)]

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker, ready};

use crate::loom::sync::Mutex;
use crate::task::coop::poll_proceed;

struct State<T> {
    value: Option<T>,
    /// The sender has sent or is gone.
    complete: bool,
    /// The receiver has closed or is gone.
    closed: bool,
    receiver: Option<Waker>,
    sender: Option<Waker>,
}

type Shared<T> = Arc<Mutex<State<T>>>;

/// A channel for one value.
pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Arc::new(Mutex::new(State { value: None, complete: false, closed: false, receiver: None, sender: None }));
    (Sender { shared: shared.clone() }, Receiver { shared: Some(shared) })
}

/// Sends the value. Dropping it ends the wait of the receiver with an error.
pub struct Sender<T> {
    shared: Shared<T>,
}

impl<T> Sender<T> {
    /// Sends the value. It never waits.
    ///
    /// # Errors
    ///
    /// The value, if the receiver has closed. `Ok` does not mean that the value will be received.
    pub fn send(self, t: T) -> Result<(), T> {
        let mut state = self.shared.lock();
        if state.closed {
            return Err(t);
        }
        state.value = Some(t);
        // The rest is `drop`'s.
        drop(state);
        Ok(())
    }

    /// Whether the receiver has closed.
    pub fn is_closed(&self) -> bool {
        self.shared.lock().closed
    }

    /// Waits until the receiver closes.
    pub async fn closed(&mut self) {
        std::future::poll_fn(|cx| self.poll_closed(cx)).await;
    }

    /// Ready once the receiver has closed.
    pub fn poll_closed(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let coop = ready!(poll_proceed(cx));
        let mut state = self.shared.lock();
        if state.closed {
            drop(state);
            coop.made_progress();
            return Poll::Ready(());
        }
        let old = state.sender.replace(cx.waker().clone());
        drop(state);
        drop(old);
        Poll::Pending
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.complete = true;
        let wakers = (state.receiver.take(), state.sender.take());
        drop(state);
        if let Some(receiver) = wakers.0 {
            receiver.wake();
        }
    }
}

/// Receives the value.
#[must_use = "Receivers do nothing unless polled"]
pub struct Receiver<T> {
    /// `None` once it has completed.
    shared: Option<Shared<T>>,
}

impl<T> Receiver<T> {
    /// Refuses a value from now on. One that was sent before can still be received.
    pub fn close(&mut self) {
        if let Some(shared) = &self.shared {
            close(shared);
        }
    }

    /// Whether there is no value, now or for good.
    pub fn is_empty(&self) -> bool {
        self.shared.as_ref().is_none_or(|shared| shared.lock().value.is_none())
    }

    /// Whether it has completed, and must not be polled again.
    pub fn is_terminated(&self) -> bool {
        self.shared.is_none()
    }

    /// Takes the value if it is there.
    ///
    /// # Errors
    ///
    /// `Empty` if it may still come, `Closed` if not.
    pub fn try_recv(&mut self) -> Result<T, error::TryRecvError> {
        let Some(shared) = &self.shared else { return Err(error::TryRecvError::Closed) };
        let mut state = shared.lock();
        let result = match state.value.take() {
            Some(value) => Ok(value),
            None if state.complete || state.closed => Err(error::TryRecvError::Closed),
            None => return Err(error::TryRecvError::Empty),
        };
        drop(state);
        self.shared = None;
        result
    }
}

fn close<T>(shared: &Shared<T>) {
    let mut state = shared.lock();
    state.closed = true;
    let sender = state.sender.take();
    drop(state);
    if let Some(sender) = sender {
        sender.wake();
    }
}

impl<T> Future for Receiver<T> {
    type Output = Result<T, error::RecvError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let Some(shared) = &this.shared else { panic!("called after complete") };
        let coop = ready!(poll_proceed(cx));
        let mut state = shared.lock();
        let result = match state.value.take() {
            Some(value) => Ok(value),
            None if state.complete || state.closed => Err(error::RecvError(())),
            None => {
                let old = state.receiver.replace(cx.waker().clone());
                drop(state);
                drop(old);
                return Poll::Pending;
            }
        };
        drop(state);
        coop.made_progress();
        this.shared = None;
        Poll::Ready(result)
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        let Some(shared) = self.shared.take() else { return };
        close(&shared);
        let left = {
            let mut state = shared.lock();
            (state.value.take(), state.receiver.take())
        };
        drop(left);
    }
}

impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

impl<T> fmt::Debug for Receiver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Receiver").finish_non_exhaustive()
    }
}

/// Errors of the channel.
pub mod error {
    use std::fmt;

    /// The sender is gone without a value.
    #[derive(Debug, Eq, PartialEq, Clone)]
    pub struct RecvError(pub(super) ());

    impl fmt::Display for RecvError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("channel closed")
        }
    }

    impl std::error::Error for RecvError {}

    /// Why there is no value now.
    #[derive(Debug, Eq, PartialEq, Clone)]
    pub enum TryRecvError {
        /// None yet.
        Empty,
        /// None ever.
        Closed,
    }

    impl fmt::Display for TryRecvError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Self::Empty => "channel empty",
                Self::Closed => "channel closed",
            })
        }
    }

    impl std::error::Error for TryRecvError {}
}
