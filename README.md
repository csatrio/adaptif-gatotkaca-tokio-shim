# adaptif-gatotkaca-tokio-shim

## `core/`: tokio's API for a runtime of your own

The crate `adaptif-gatotkaca-tokio-shim` in `core/` is the part that **works**: tokio's `io` and `sync`, and `fs`, `net`, `time`, `task` and
`runtime` on a runtime of yours, each as far as `gatotkaca-web`, `reqwest` and `salvo` need it: no `sync::Barrier`, `process` or `signal`, for one. It knows no runtime, so there is no circle of dependencies:

```text
application ──> tokio (the runtime's crate of that name) ──> adaptif-gatotkaca-tokio-shim
                              └───────────────────────────> the runtime
```

A runtime brings a crate named `tokio` that applications patch in. In it one type, a handle to the runtime, implements the traits of `backend`
(`CoopImpl`, `HandleImpl`, `TimeImpl`, `NetImpl`), and one line writes tokio's modules:

```rust
adaptif_gatotkaca_tokio_shim::tokio!(crate::Backend);
```

`tokio-shim/` of [adaptif-gatotkaca-snap](https://github.com/csatrio/adaptif-gatotkaca-snap) is the example, some 500 lines. On it pass 978 of tokio's and
tokio-util's own tests and the test suite of `gatotkaca-web`. An application then needs only `[patch.crates-io] tokio = ...`, and no call at its start.

Calls are dispatched statically: nothing is boxed for a socket or a timer, and dropping a socket closes it. The budget that `mpsc` or `duplex` take from is joined by the
linker, since they have no runtime in their type; a program without one does not link. What is missing is an error of the compiler.

tokio's macros are all here, by tokio's features: `pin!` always, `task_local!` with `rt`, and with `macros` `select!`, `join!`, `try_join!`, `#[tokio::main]` and
`#[tokio::test]`. The crate `tokio` of the runtime declares the feature `macros` and passes it on. Of the options of the two attributes, `flavor`, `worker_threads`
and `crate` work; `start_paused`, `unhandled_panic` and `name` need what no runtime brings here. `macros` compiles `tokio-macros` and `syn` 3, and nothing does without it.

## `tokio-util/` and `tokio-rustls/`: the two on a backend of your choice

Both are upstream's code, tokio-util 0.7.20 and tokio-rustls 0.26.6, with all of upstream's features and the same API. They stand on **whichever package is named
`tokio`** in the build: that of a runtime, as above, or the real one. An application patches them in beside it:

```toml
[patch.crates-io]
tokio = { git = "https://github.com/csatrio/adaptif-gatotkaca-snap", tag = "..." }
tokio-util = { git = "https://github.com/csatrio/adaptif-gatotkaca-tokio-shim", tag = "..." }
tokio-rustls = { git = "https://github.com/csatrio/adaptif-gatotkaca-tokio-shim", tag = "..." }
```

The crates of crates.io work on such a `tokio` as well, since these two add nothing to `tokio-util`. What `tokio-rustls` adds is the choice of the TLS library.
`salvo` 1.3.1 compiles on the three with every feature, and answers over HTTPS (`just test-salvo` in adaptif-gatotkaca-snap).

**Check that the patches are used.** Cargo only warns when one is not, and takes the crate of crates.io: `cargo tree -i tokio` must show one version, that of the runtime.

### Where the TLS comes from

| To change | Do this |
|---|---|
| The cryptography beneath rustls | the feature `ring` or `aws_lc_rs`; or neither, and a `CryptoProvider` of your own in the config (`ServerConfig::builder_with_provider`) |
| rustls itself, for a fork of the same API | `[patch.crates-io] rustls = ...` |
| The TLS library | implement the traits of `tokio_rustls::source` |

For the last, `Session` is a connection without I/O: bytes of the wire in and out, plaintext in and out. `ClientSource` and `ServerSource` make one from a config. rustls is the
default of every type parameter, so whoever uses rustls writes nothing of this:

```rust
let connector = TlsConnector::<MyTls>::with_config(config);
let stream: client::TlsStream<TcpStream, MyConnection> = connector.connect(name, tcp).await?;
```

`tokio-rustls/tests/source.rs` has a small one, complete. `LazyConfigAcceptor` and the enum `tokio_rustls::TlsStream` are for rustls alone. A crate that names rustls's own types,
as salvo does with `ServerConfig`, stays with rustls: there the first two rows are the choice. rustls is always compiled, as its types are the defaults, but without a provider if none is asked for.

## Developing

Rules for working in this repository are in `AGENTS.md`; the documents are indexed in `docs/README.md`.

A fresh clone has no `vendor/` directory, since upstream's sources are git-ignored. `just vendor-sync` fetches the pinned ones, with which the copies here are compared.

| Task | Command |
|---|---|
| Fetch the pinned upstream sources | `just vendor-sync [crate]` |
| Compare the copies with them | `just check-copies` |
| Format, lint and run all checks and tests | `just verify` |

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.

The crates hold sources of tokio, tokio-util and tokio-rustls; their copyright notices are in
[NOTICE](./NOTICE).

Copyright © 2026 [PT Adaptif Sinergi Dinamis](https://adaptif.co.id/).
