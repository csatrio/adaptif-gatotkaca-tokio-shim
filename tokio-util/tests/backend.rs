//! That the crate stands on the package `tokio` of the build, whichever that is: here the real one. On snap it passes upstream's own tests, too
//! (`just test-tokio` in adaptif-gatotkaca-snap).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{duplex, AsyncReadExt};
use tokio::sync::mpsc;
use tokio_util::codec::{Framed, LinesCodec};
use tokio_util::io::{ReaderStream, StreamReader, SyncIoBridge};
use tokio_util::sync::{CancellationToken, PollSender};
use tokio_util::task::{JoinMap, TaskTracker};
use tokio_util::time::DelayQueue;

#[tokio::test]
async fn frames_go_over_a_pipe_of_tokio() {
    let (near, far) = duplex(8);
    let (mut near, mut far) = (Framed::new(near, LinesCodec::new()), Framed::new(far, LinesCodec::new()));
    let send = async { near.send("longer than the pipe".to_owned()).await.unwrap() };
    let ((), line) = tokio::join!(send, far.next());
    assert_eq!(line.unwrap().unwrap(), "longer than the pipe");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn tasks_channels_and_blocking_calls_are_those_of_tokio() {
    let (token, tracker) = (CancellationToken::new(), TaskTracker::new());
    let task = tracker.spawn(token.child_token().cancelled_owned());
    token.cancel();
    tracker.close();
    tracker.wait().await;
    task.await.unwrap();

    let mut map = JoinMap::new();
    map.spawn("key", async { 1 });
    let (key, output) = map.join_next().await.unwrap();
    assert_eq!((key, output.unwrap()), ("key", 1));

    let (sender, mut receiver) = mpsc::channel(1);
    PollSender::new(sender).send(2).await.unwrap();
    assert_eq!(receiver.recv().await, Some(2));

    let reader = StreamReader::new(ReaderStream::new(&b"read by a blocking call"[..]));
    let mut bridge = SyncIoBridge::new(reader);
    let text = tokio::task::spawn_blocking(move || std::io::read_to_string(&mut bridge).unwrap()).await.unwrap();
    assert_eq!(text, "read by a blocking call");
}

#[tokio::test]
async fn timers_are_those_of_tokio() {
    let mut queue = DelayQueue::new();
    queue.insert("second", Duration::from_millis(20));
    queue.insert("first", Duration::from_millis(1));
    assert_eq!(queue.next().await.unwrap().into_inner(), "first");
    assert_eq!(queue.next().await.unwrap().into_inner(), "second");
    let mut nothing = Vec::new();
    assert_eq!(tokio::io::empty().read_to_end(&mut nothing).await.unwrap(), 0);
}
