//! Tasks that are awaited together.

#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::poll_fn;
use std::panic;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::task::{Context, Poll, Wake, Waker, ready};

use super::coop::poll_proceed;
use super::{AbortHandle, Id, JoinError, JoinHandle, LocalSet};
use crate::backend::HandleImpl;
use crate::loom::sync::Mutex;
use crate::runtime::Handle;

/// Tasks whose outputs come in the order in which they end. Dropping it cancels them.
pub struct JoinSet<B: HandleImpl, T> {
    tasks: HashMap<u64, Entry<B, T>>,
    next: u64,
    news: Arc<News>,
}

struct Entry<B: HandleImpl, T> {
    handle: JoinHandle<B, T>,
    alarm: Arc<Alarm>,
}

/// What the tasks tell the set.
#[derive(Default)]
struct News(Mutex<State>);

#[derive(Default)]
struct State {
    /// The tasks to look at: new ones, and those that woke their alarm.
    due: VecDeque<u64>,
    /// Who waits for the next one.
    waiting: Option<Waker>,
}

/// The waker of one task.
struct Alarm {
    task: u64,
    /// It is in `due` already.
    rung: AtomicBool,
    news: Arc<News>,
}

impl Wake for Alarm {
    fn wake(self: Arc<Self>) {
        if self.rung.swap(true, SeqCst) {
            return;
        }
        let mut state = self.news.0.lock();
        state.due.push_back(self.task);
        let waiting = state.waiting.take();
        drop(state);
        if let Some(waiting) = waiting {
            waiting.wake();
        }
    }
}

impl<B: HandleImpl, T> JoinSet<B, T> {
    /// Without tasks.
    pub fn new() -> Self {
        Self { tasks: HashMap::new(), next: 0, news: Arc::default() }
    }

    /// How many tasks it has, those included that have ended and whose output was not taken.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

impl<B: HandleImpl, T: 'static> JoinSet<B, T> {
    /// Runs `task` on the runtime of this thread.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn spawn<F>(&mut self, task: F) -> AbortHandle<B>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send,
    {
        self.insert(super::spawn(task))
    }

    /// Runs `task` on the runtime of `handle`.
    #[track_caller]
    pub fn spawn_on<F>(&mut self, task: F, handle: &Handle<B>) -> AbortHandle<B>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send,
    {
        self.insert(handle.spawn(task))
    }

    /// Runs `task`, which is not `Send`, on this thread, which is in the `block_on` of a `LocalRuntime`.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime, and on one that runs its tasks on a pool.
    #[track_caller]
    pub fn spawn_local<F>(&mut self, task: F) -> AbortHandle<B>
    where
        F: Future<Output = T> + 'static,
    {
        self.insert(super::spawn_local(task))
    }

    /// tokio's, for a set that has no value here.
    #[track_caller]
    pub fn spawn_local_on<F>(&mut self, task: F, local_set: &LocalSet<B>) -> AbortHandle<B>
    where
        F: Future<Output = T> + 'static,
    {
        self.insert(local_set.spawn_local(task))
    }

    /// Runs `f`, which may block, on the blocking pool.
    ///
    /// # Panics
    ///
    /// Panics outside a runtime.
    #[track_caller]
    pub fn spawn_blocking<F>(&mut self, f: F) -> AbortHandle<B>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send,
    {
        self.insert(super::spawn_blocking(f))
    }

    /// Runs `f`, which may block, on the blocking pool of `handle`.
    #[track_caller]
    pub fn spawn_blocking_on<F>(&mut self, f: F, handle: &Handle<B>) -> AbortHandle<B>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send,
    {
        self.insert(handle.spawn_blocking(f))
    }

    fn insert(&mut self, handle: JoinHandle<B, T>) -> AbortHandle<B> {
        let abort = handle.abort_handle();
        let task = self.next;
        self.next += 1;
        // Due from the start: only a poll tells the task whom to wake.
        let alarm = Arc::new(Alarm { task, rung: AtomicBool::new(false), news: self.news.clone() });
        self.tasks.insert(task, Entry { handle, alarm: alarm.clone() });
        alarm.wake();
        abort
    }

    /// Looks at the due tasks until one has ended. `None`: none has, and `waiting` is told of the next.
    fn next_ended(&mut self, waiting: Option<&Waker>) -> Option<(Id, Result<T, JoinError>)> {
        loop {
            let mut state = self.news.0.lock();
            let Some(task) = state.due.pop_front() else {
                let old = waiting.and_then(|waker| state.waiting.replace(waker.clone()));
                drop(state);
                drop(old);
                return None;
            };
            drop(state);
            let Some(entry) = self.tasks.get_mut(&task) else { continue };
            // Before the poll: it may wake again while that goes on.
            entry.alarm.rung.store(false, SeqCst);
            let waker = Waker::from(entry.alarm.clone());
            if let Poll::Ready(output) = entry.handle.poll_free(&mut Context::from_waker(&waker)) {
                let id = entry.handle.id();
                self.tasks.remove(&task);
                return Some((id, output));
            }
        }
    }

    fn poll_ended(&mut self, cx: &mut Context<'_>) -> Poll<Option<(Id, Result<T, JoinError>)>> {
        let coop = ready!(poll_proceed(cx));
        if self.is_empty() {
            coop.made_progress();
            return Poll::Ready(None);
        }
        match self.next_ended(Some(cx.waker())) {
            None => Poll::Pending,
            ended => {
                coop.made_progress();
                Poll::Ready(ended)
            }
        }
    }

    /// The output of the next task that ends, `None` without tasks. Dropping the future loses none.
    pub async fn join_next(&mut self) -> Option<Result<T, JoinError>> {
        poll_fn(|cx| self.poll_join_next(cx)).await
    }

    /// As [`join_next`](Self::join_next), with the id of the task.
    pub async fn join_next_with_id(&mut self) -> Option<Result<(Id, T), JoinError>> {
        poll_fn(|cx| self.poll_join_next_with_id(cx)).await
    }

    /// The output of a task that has ended, if there is one.
    pub fn try_join_next(&mut self) -> Option<Result<T, JoinError>> {
        self.next_ended(None).map(|(_, output)| output)
    }

    /// As [`try_join_next`](Self::try_join_next), with the id of the task.
    pub fn try_join_next_with_id(&mut self) -> Option<Result<(Id, T), JoinError>> {
        self.next_ended(None).map(|(id, output)| output.map(|output| (id, output)))
    }

    /// Ready with the output of the next task that ends, or with `None` without tasks.
    pub fn poll_join_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<T, JoinError>>> {
        self.poll_ended(cx).map(|ended| ended.map(|(_, output)| output))
    }

    /// As [`poll_join_next`](Self::poll_join_next), with the id of the task.
    pub fn poll_join_next_with_id(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<(Id, T), JoinError>>> {
        self.poll_ended(cx).map(|ended| ended.map(|(id, output)| output.map(|output| (id, output))))
    }

    /// Cancels the tasks and waits until they have ended.
    pub async fn shutdown(&mut self) {
        self.abort_all();
        while self.join_next().await.is_some() {}
    }

    /// The outputs of all tasks, in the order in which they end.
    ///
    /// # Panics
    ///
    /// Panics if one panicked, with what it did, or was cancelled.
    pub async fn join_all(mut self) -> Vec<T> {
        let mut outputs = Vec::with_capacity(self.len());
        while let Some(output) = self.join_next().await {
            match output {
                Ok(output) => outputs.push(output),
                Err(error) if error.is_panic() => panic::resume_unwind(error.into_panic()),
                Err(error) => panic!("{error}"),
            }
        }
        outputs
    }

    /// Cancels the tasks. They stay until their ends were taken.
    pub fn abort_all(&mut self) {
        self.tasks.values().for_each(|entry| entry.handle.abort());
    }

    /// Lets the tasks run on, and forgets them.
    pub fn detach_all(&mut self) {
        self.tasks.clear();
    }
}

impl<B: HandleImpl, T> Drop for JoinSet<B, T> {
    fn drop(&mut self) {
        self.tasks.values().for_each(|entry| entry.handle.abort());
    }
}

impl<B: HandleImpl, T> fmt::Debug for JoinSet<B, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinSet").field("len", &self.len()).finish()
    }
}

impl<B: HandleImpl, T> Default for JoinSet<B, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<B, T, F> FromIterator<F> for JoinSet<B, T>
where
    B: HandleImpl,
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    fn from_iter<I: IntoIterator<Item = F>>(tasks: I) -> Self {
        let mut set = Self::new();
        set.extend(tasks);
        set
    }
}

impl<B, T, F> Extend<F> for JoinSet<B, T>
where
    B: HandleImpl,
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    fn extend<I: IntoIterator<Item = F>>(&mut self, tasks: I) {
        for task in tasks {
            self.spawn(task);
        }
    }
}
