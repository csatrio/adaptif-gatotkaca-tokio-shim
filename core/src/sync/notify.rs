//! Wakes tasks, without a value.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use super::wake_all;
use crate::loom::sync::Mutex;

/// Notifies one task, or all that wait.
///
/// [`notify_one`](Self::notify_one) with nobody waiting is kept for the next one to come. [`notify_waiters`](Self::notify_waiters) is not, but
/// it reaches every [`Notified`] that exists, polled or not.
#[derive(Debug, Default)]
pub struct Notify(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// A `notify_one` that nobody has taken. Never set while somebody waits.
    permit: bool,
    /// How many times `notify_waiters` was called. A waiter from before the last call is notified.
    rounds: u64,
    next_id: u64,
    /// Who waits, the oldest first, and the waker once there is one.
    waiting: BTreeMap<u64, Option<Waker>>,
    /// Who was picked by `notify_one` and does not know yet, and whether the pick was of the last.
    picked: BTreeMap<u64, Pick>,
}

#[derive(Debug, Clone, Copy)]
enum Pick {
    First,
    Last,
}

impl State {
    /// Hands one notification to a waiter, or keeps it.
    fn notify(&mut self, pick: Pick) -> Option<Waker> {
        let next = match pick {
            Pick::First => self.waiting.pop_first(),
            Pick::Last => self.waiting.pop_last(),
        };
        let Some((id, waker)) = next else {
            self.permit = true;
            return None;
        };
        self.picked.insert(id, pick);
        waker
    }
}

impl Notify {
    /// With no notification kept.
    pub fn new() -> Self {
        Self::default()
    }

    /// Waits for a notification. The order of the waiters is that of their first polls.
    pub fn notified(&self) -> Notified<'_> {
        Notified { notify: self, round: self.0.lock().rounds, place: Place::New }
    }

    /// Notifies the task that has waited longest, or the next one to come.
    pub fn notify_one(&self) {
        self.notify(Pick::First);
    }

    /// Notifies the task that came last, or the next one to come.
    pub fn notify_last(&self) {
        self.notify(Pick::Last);
    }

    fn notify(&self, pick: Pick) {
        let waker = self.0.lock().notify(pick);
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Notifies every [`Notified`] that exists now.
    pub fn notify_waiters(&self) {
        let mut state = self.0.lock();
        state.rounds += 1;
        let waiting = std::mem::take(&mut state.waiting);
        drop(state);
        wake_all(waiting.into_values().flatten());
    }
}

/// From [`Notify::notified`].
#[derive(Debug)]
#[must_use = "futures do nothing unless you `.await` or poll them"]
pub struct Notified<'a> {
    notify: &'a Notify,
    /// `State::rounds` when this was made.
    round: u64,
    place: Place,
}

#[derive(Debug)]
enum Place {
    /// Not polled yet.
    New,
    /// In `waiting` or `picked` under this number, or in neither after a `notify_waiters`.
    Waiting(u64),
    Done,
}

impl Notified<'_> {
    /// Begins to wait without a poll, so that a `notify_one` from now on reaches this future. `true` if it is notified already.
    pub fn enable(self: Pin<&mut Self>) -> bool {
        self.get_mut().poll_notified(None).is_ready()
    }

    fn poll_notified(&mut self, waker: Option<&Waker>) -> Poll<()> {
        let mut state = self.notify.0.lock();
        let id = match self.place {
            Place::Done => return Poll::Ready(()),
            Place::New if state.rounds != self.round || std::mem::take(&mut state.permit) => {
                self.place = Place::Done;
                return Poll::Ready(());
            }
            Place::New => {
                state.next_id += 1;
                state.next_id
            }
            Place::Waiting(id) if state.picked.remove(&id).is_some() || state.rounds != self.round => {
                self.place = Place::Done;
                return Poll::Ready(());
            }
            Place::Waiting(id) => id,
        };
        self.place = Place::Waiting(id);
        let kept = state.waiting.entry(id).or_default();
        let new = waker.filter(|waker| !kept.as_ref().is_some_and(|kept| kept.will_wake(waker))).cloned();
        let old = if new.is_some() { std::mem::replace(kept, new) } else { None };
        drop(state);
        drop(old);
        Poll::Pending
    }
}

impl Future for Notified<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        self.get_mut().poll_notified(Some(cx.waker()))
    }
}

impl Drop for Notified<'_> {
    fn drop(&mut self) {
        let Place::Waiting(id) = self.place else { return };
        let mut state = self.notify.0.lock();
        let own = state.waiting.remove(&id);
        // Picked, and gone before it knew: the notification goes to the next.
        let next = state.picked.remove(&id).and_then(|pick| state.notify(pick));
        drop(state);
        drop(own);
        if let Some(next) = next {
            next.wake();
        }
    }
}
