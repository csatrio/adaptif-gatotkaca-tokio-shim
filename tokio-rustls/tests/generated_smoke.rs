//! Smoke test: the generated tokio-rustls crate exports its core public types.

fn assert_type<T>() {}

#[test]
fn generated_tokio_rustls_public_types_are_exported() {
    assert_type::<tokio_rustls::TlsConnector>();
    assert_type::<tokio_rustls::TlsAcceptor>();
    assert_type::<tokio_rustls::client::TlsConnector>();
    assert_type::<tokio_rustls::server::TlsAcceptor>();
}
