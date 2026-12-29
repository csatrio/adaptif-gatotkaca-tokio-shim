//! Smoke test: the generated tokio-util crate exports its core public types.

fn assert_type<T>() {}

#[test]
fn generated_tokio_util_public_types_are_exported() {
    assert_type::<tokio_util::sync::CancellationToken>();
    assert_type::<tokio_util::sync::WaitForCancellationFutureOwned>();
    assert_type::<tokio_util::sync::DropGuard>();
    assert_type::<tokio_util::sync::PollSemaphore>();
    assert_type::<tokio_util::sync::cancellation_token::CancellationToken>();
    assert_type::<tokio_util::sync::cancellation_token::guard::DropGuard>();
    assert_type::<tokio_util::task::LocalPoolHandle>();
    assert_type::<tokio_util::task::TaskTracker>();
    assert_type::<tokio_util::task::task_tracker::TaskTrackerToken>();
}
