//! Smoke test: the generated tokio crate exports its core public types.

fn assert_type<T>() {}

#[test]
fn generated_tokio_public_types_are_exported() {
    assert_type::<tokio::net::TcpStream>();
    assert_type::<tokio::net::TcpListener>();
    assert_type::<tokio::net::TcpSocket>();
    assert_type::<tokio::net::UdpSocket>();
    assert_type::<tokio::time::Instant>();
    assert_type::<tokio::time::Interval>();
    assert_type::<tokio::time::Sleep>();
    assert_type::<tokio::runtime::Builder>();
    assert_type::<tokio::runtime::Runtime>();
    assert_type::<tokio::runtime::Handle>();
    assert_type::<tokio::task::LocalSet>();
    assert_type::<tokio::sync::Notify>();
    assert_type::<tokio::sync::Semaphore>();
}
