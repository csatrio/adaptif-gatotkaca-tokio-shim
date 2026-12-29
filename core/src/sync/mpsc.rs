//! Channels from many senders to one receiver.

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::task::{Context, Poll, Waker, ready};

use super::{Notify, Semaphore, TryAcquireError};
use crate::loom::sync::Mutex;
use crate::task::coop::poll_proceed;
use error::{SendError, TryRecvError, TrySendError};

/// A channel that holds `buffer` values: more senders than that wait.
///
/// # Panics
///
/// Panics if `buffer` is zero or more than [`Semaphore::MAX_PERMITS`].
#[track_caller]
pub fn channel<T>(buffer: usize) -> (Sender<T>, Receiver<T>) {
    assert!(buffer > 0, "mpsc bounded channel requires buffer > 0");
    let chan = Chan::new(Some(Room { free: Semaphore::new(buffer), size: buffer }));
    (Sender(Handle(chan.clone())), Receiver(chan))
}

/// A channel without a limit: sending never waits.
pub fn unbounded_channel<T>() -> (UnboundedSender<T>, UnboundedReceiver<T>) {
    let chan = Chan::new(None);
    (UnboundedSender(Handle(chan.clone())), UnboundedReceiver(chan))
}

struct Chan<T> {
    state: Mutex<State<T>>,
    /// Only of a bounded channel.
    room: Option<Room>,
    /// Tells the senders that the receiver has closed.
    closed: Notify,
}

struct Room {
    /// One permit for each value that fits. A permit taken is a value in the queue, or somebody who will send one.
    free: Semaphore,
    size: usize,
}

struct State<T> {
    queue: VecDeque<T>,
    senders: usize,
    closed: bool,
    receiver: Option<Waker>,
}

impl<T> Chan<T> {
    fn new(room: Option<Room>) -> Arc<Self> {
        let state = State { queue: VecDeque::new(), senders: 1, closed: false, receiver: None };
        Arc::new(Self { state: Mutex::new(state), room, closed: Notify::new() })
    }

    /// Queues a value. The caller has a permit if the channel is bounded; such a value is taken even after the receiver has closed.
    fn push(&self, value: T) -> Result<(), T> {
        let mut state = self.state.lock();
        if state.closed && self.room.is_none() {
            return Err(value);
        }
        state.queue.push_back(value);
        let receiver = state.receiver.take();
        drop(state);
        if let Some(receiver) = receiver {
            receiver.wake();
        }
        Ok(())
    }

    /// Gives a permit back that brought no value.
    fn release(&self) {
        let Some(room) = &self.room else { return };
        room.free.add_permits(1);
        // A closed receiver waits for the last permit.
        let receiver = self.state.lock().receiver.take();
        if let Some(receiver) = receiver {
            receiver.wake();
        }
    }

    /// Waits for a permit. `false` if the receiver has closed.
    async fn reserve(&self, room: &Room) -> bool {
        /// Dropped after the wait. Given up between being granted a permit and knowing it, the wait gives it back to the semaphore, which
        /// does not know that a closed receiver may be waiting for just that one.
        struct Nudge<'a, T>(&'a Chan<T>);

        impl<T> Drop for Nudge<'_, T> {
            fn drop(&mut self) {
                let mut state = self.0.state.lock();
                let receiver = if state.closed { state.receiver.take() } else { None };
                drop(state);
                if let Some(receiver) = receiver {
                    receiver.wake();
                }
            }
        }

        let _nudge = Nudge(self);
        room.free.take(1).await.is_ok()
    }

    fn is_closed(&self) -> bool {
        self.state.lock().closed
    }

    /// Only for a bounded channel.
    fn room(&self) -> &Room {
        let Some(room) = &self.room else { unreachable!("made with room by `channel`") };
        room
    }

    /// The next value. `Err` says why there is none.
    fn pop(&self, state: &mut State<T>) -> Result<T, TryRecvError> {
        if let Some(value) = state.queue.pop_front() {
            return Ok(value);
        }
        // Whoever had a permit when the receiver closed may still send.
        let over = state.senders == 0 || state.closed && self.room.as_ref().is_none_or(|room| room.free.idle_permits() == room.size);
        Err(if over { TryRecvError::Disconnected } else { TryRecvError::Empty })
    }

    /// After a value left the queue: another one fits.
    fn popped(&self) {
        if let Some(room) = &self.room {
            room.free.add_permits(1);
        }
    }

    fn try_recv(&self) -> Result<T, TryRecvError> {
        let result = self.pop(&mut self.state.lock());
        if result.is_ok() {
            self.popped();
        }
        result
    }

    fn poll_recv(&self, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let coop = ready!(poll_proceed(cx));
        let mut state = self.state.lock();
        match self.pop(&mut state) {
            Err(TryRecvError::Empty) => {
                let old = state.receiver.replace(cx.waker().clone());
                drop(state);
                drop(old);
                Poll::Pending
            }
            result => {
                drop(state);
                coop.made_progress();
                if result.is_ok() {
                    self.popped();
                }
                Poll::Ready(result.ok())
            }
        }
    }

    fn close(&self) {
        let before = std::mem::replace(&mut self.state.lock().closed, true);
        if !before {
            if let Some(room) = &self.room {
                room.free.close();
            }
            self.closed.notify_waiters();
        }
    }

    /// The receiver is gone: nobody will take what is queued.
    fn abandon(&self) {
        self.close();
        let mut state = self.state.lock();
        let left = std::mem::take(&mut state.queue);
        let receiver = state.receiver.take();
        drop(state);
        for value in left {
            drop(value);
            self.popped();
        }
        drop(receiver);
    }
}

/// A sender's share of the channel, counted.
struct Handle<T>(Arc<Chan<T>>);

impl<T> Handle<T> {
    async fn closed(&self) {
        loop {
            // Made before the look at the flag, so that a close in between is not missed.
            let notified = self.0.closed.notified();
            if self.0.is_closed() {
                return;
            }
            notified.await;
        }
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        self.0.state.lock().senders += 1;
        Self(self.0.clone())
    }
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock();
        state.senders -= 1;
        let receiver = if state.senders == 0 { state.receiver.take() } else { None };
        drop(state);
        if let Some(receiver) = receiver {
            receiver.wake();
        }
    }
}

/// Sends to a bounded channel.
pub struct Sender<T>(Handle<T>);

impl<T> Sender<T> {
    fn room(&self) -> &Room {
        self.0.0.room()
    }

    /// Sends a value once there is room for it.
    ///
    /// # Errors
    ///
    /// The value, if the receiver has closed.
    pub async fn send(&self, value: T) -> Result<(), SendError<T>> {
        if !self.0.0.reserve(self.room()).await {
            return Err(SendError(value));
        }
        self.0.0.push(value).map_err(SendError)
    }

    /// Sends a value if there is room for it now.
    ///
    /// # Errors
    ///
    /// The value, if there is none or the receiver has closed.
    pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        match self.room().free.try_take(1) {
            Ok(()) => self.0.0.push(value).map_err(TrySendError::Closed),
            Err(TryAcquireError::Closed) => Err(TrySendError::Closed(value)),
            Err(TryAcquireError::NoPermits) => Err(TrySendError::Full(value)),
        }
    }

    /// Waits for room for one value, and keeps it.
    ///
    /// # Errors
    ///
    /// If the receiver has closed.
    pub async fn reserve_owned(self) -> Result<OwnedPermit<T>, SendError<()>> {
        if !self.0.0.reserve(self.room()).await {
            return Err(SendError(()));
        }
        Ok(OwnedPermit(Some(self)))
    }

    /// Waits until the receiver closes.
    pub async fn closed(&self) {
        self.0.closed().await;
    }

    /// Whether the receiver has closed.
    pub fn is_closed(&self) -> bool {
        self.0.0.is_closed()
    }

    /// How many values fit now.
    pub fn capacity(&self) -> usize {
        self.room().free.available_permits()
    }

    /// How many values fit an empty channel.
    pub fn max_capacity(&self) -> usize {
        self.room().size
    }
}

impl<T> Receiver<T> {
    /// How many values fit now.
    pub fn capacity(&self) -> usize {
        self.0.room().free.available_permits()
    }

    /// How many values fit an empty channel.
    pub fn max_capacity(&self) -> usize {
        self.0.room().size
    }
}

/// Sends to an unbounded channel.
pub struct UnboundedSender<T>(Handle<T>);

impl<T> UnboundedSender<T> {
    /// Sends a value.
    ///
    /// # Errors
    ///
    /// The value, if the receiver has closed.
    pub fn send(&self, message: T) -> Result<(), SendError<T>> {
        self.0.0.push(message).map_err(SendError)
    }

    /// Waits until the receiver closes.
    pub async fn closed(&self) {
        self.0.closed().await;
    }

    /// Whether the receiver has closed.
    pub fn is_closed(&self) -> bool {
        self.0.0.is_closed()
    }
}

/// Room for one value, with the sender it came from. Dropping it gives the room back.
pub struct OwnedPermit<T>(Option<Sender<T>>);

impl<T> OwnedPermit<T> {
    /// Sends the value, and gives the sender back.
    pub fn send(mut self, value: T) -> Sender<T> {
        let Some(sender) = self.0.take() else { unreachable!("taken only by the methods that consume the permit") };
        // A bounded channel takes every value that has a permit.
        let _ = sender.0.0.push(value);
        sender
    }

    /// Gives the room and the sender back.
    pub fn release(mut self) -> Sender<T> {
        let Some(sender) = self.0.take() else { unreachable!("taken only by the methods that consume the permit") };
        sender.0.0.release();
        sender
    }
}

impl<T> Drop for OwnedPermit<T> {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            sender.0.0.release();
        }
    }
}

/// Both receivers have the same calls.
macro_rules! receiver {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub struct $name<T>(Arc<Chan<T>>);

        impl<T> $name<T> {
            /// The next value, `None` once no more will come.
            pub async fn recv(&mut self) -> Option<T> {
                std::future::poll_fn(|cx| self.poll_recv(cx)).await
            }

            /// Ready with the next value, or `None` once no more will come.
            pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<T>> {
                self.0.poll_recv(cx)
            }

            /// The next value if it is there.
            ///
            /// # Errors
            ///
            /// `Empty` if it may still come, `Disconnected` if not.
            pub fn try_recv(&mut self) -> Result<T, TryRecvError> {
                self.0.try_recv()
            }

            /// How many values wait to be received.
            pub fn len(&self) -> usize {
                self.0.state.lock().queue.len()
            }

            /// Whether no value waits to be received.
            pub fn is_empty(&self) -> bool {
                self.len() == 0
            }

            /// Whether no more can be sent: it was closed, or all senders are gone.
            pub fn is_closed(&self) -> bool {
                let state = self.0.state.lock();
                state.closed || state.senders == 0
            }

            /// Refuses new values. What was sent before can still be received.
            pub fn close(&mut self) {
                self.0.close();
            }
        }

        impl<T> Drop for $name<T> {
            fn drop(&mut self) {
                self.0.abandon();
            }
        }

        impl<T> fmt::Debug for $name<T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }
    };
}
receiver!(
    /// Receives from a bounded channel.
    Receiver
);
receiver!(
    /// Receives from an unbounded channel.
    UnboundedReceiver
);

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Clone for UnboundedSender<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

impl<T> fmt::Debug for UnboundedSender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnboundedSender").finish_non_exhaustive()
    }
}

impl<T> fmt::Debug for OwnedPermit<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnedPermit").finish_non_exhaustive()
    }
}

/// Errors of the channels.
pub mod error {
    use std::fmt;

    /// The receiver has closed. Holds the value.
    #[derive(PartialEq, Eq, Clone, Copy)]
    pub struct SendError<T>(pub T);

    impl<T> fmt::Debug for SendError<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("SendError").finish_non_exhaustive()
        }
    }

    impl<T> fmt::Display for SendError<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("channel closed")
        }
    }

    impl<T> std::error::Error for SendError<T> {}

    /// The value could not be sent at once.
    #[derive(PartialEq, Eq, Clone, Copy)]
    pub enum TrySendError<T> {
        /// There is no room.
        Full(T),
        /// The receiver has closed.
        Closed(T),
    }

    impl<T> fmt::Debug for TrySendError<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Self::Full(_) => "Full(..)",
                Self::Closed(_) => "Closed(..)",
            })
        }
    }

    impl<T> fmt::Display for TrySendError<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Self::Full(_) => "no available capacity",
                Self::Closed(_) => "channel closed",
            })
        }
    }

    impl<T> std::error::Error for TrySendError<T> {}

    /// Why there is no value now.
    #[derive(PartialEq, Eq, Clone, Copy, Debug)]
    pub enum TryRecvError {
        /// None yet.
        Empty,
        /// None ever.
        Disconnected,
    }

    impl fmt::Display for TryRecvError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Self::Empty => "receiving on an empty channel",
                Self::Disconnected => "receiving on a closed channel",
            })
        }
    }

    impl std::error::Error for TryRecvError {}
}
