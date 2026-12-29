# adaptif-gatotkaca-tokio-shim

A shim for `tokio`, `tokio-rustls` and `tokio-util`.

Status: repository scaffold with upstream tokio 1.55.1 vendored under `vendor/tokio/`; the extraction pass and the
shim behavior are not implemented yet.

The package is named `tokio`, version `1.55.1+shim.0`, and is not published. Dependents replace the registry crate
through cargo's patch table:

```toml
[patch.crates-io]
tokio = { path = "path/to/adaptif-gatotkaca-tokio-shim" }
```

## Target dependency set

The shim serves this dependency set:

```toml
tokio = { version = "1.55", default-features = false, features = ["io-util", "net", "rt-multi-thread", "time"] }
tokio-rustls = { version = "0.26", default-features = false, features = ["ring"] }
tokio-util = { version = "0.7", default-features = false, features = ["rt"] }
```

## Developing

Rules for working in this repository are in `AGENTS.md`; the documents are indexed in `docs/README.md`.
