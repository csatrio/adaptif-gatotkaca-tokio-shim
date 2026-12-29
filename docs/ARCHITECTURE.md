# ARCHITECTURE

The workspace as built, now. The changes that led here are in `CHANGELOG.md`, the decisions in `QA.md`.

## Purpose

tokio's API on a runtime of one's own. `core/` is that API without a runtime; a runtime makes its package `tokio` of it. `tokio-util/` and `tokio-rustls/` stand on whichever
package has that name.

```text
application ──> tokio-util, tokio-rustls ──> tokio (the runtime's, or the real one) ──> core/ (adaptif-gatotkaca-tokio-shim)
                       │                          └────────────────────────────────────> the runtime
                       └──> rustls ──> ring, aws-lc-rs or the application's CryptoProvider
```

## Structure

- `core/`: package `adaptif-gatotkaca-tokio-shim` `0.1.0`, the one with behavior. Its API is tokio 1.55.1's, as far as `gatotkaca-web`, `reqwest` and `salvo` need it.
  - `backend.rs`: what a runtime implements. `HandleImpl` is the root, a handle that is `Clone + Send + Sync`; `RuntimeImpl`, `TimeImpl` and `NetImpl` hang on it, and
    the objects are associated types (`TcpStreamImpl`, `UdpSocketImpl`, `JoinHandleImpl`, ...).
  - `bind.rs`: `tokio!` writes the modules `fs`, `io`, `net`, `runtime`, `sync`, `task` and `time` in the crate that calls it: aliases such as
    `type TcpStream = net::TcpStream<Backend>`, and functions that name the backend.
  - `macros/`: `select!`, `join!` and `try_join!`, tokio's files, with what they expand to in `support.rs` and `future/maybe_done.rs`. `task_local!` is in
    `task/task_local.rs`. `#[main]`, `#[test]` and two helpers of `select!` are those of the crate `tokio-macros`. `tokio!` exports them all.
  - `task/coop.rs`: the budget, and whether a thread may be blocked: five functions that `coop!` defines and the linker finds.
  - `io/`, `time/error.rs` and `time/instant.rs`: tokio's files. `time/interval.rs` and `time/timeout.rs`: tokio's, made generic.
  - `sync/`: `Notify`, `Semaphore`, `mpsc` and `oneshot` are written here, on std's locks. `Mutex`, `RwLock`, `OnceCell`, `broadcast` and `watch` are tokio's files over them;
    `batch_semaphore.rs` is the semaphore as those know it.
  - `fs/`: tokio's files. `blocking.rs` runs their calls on the backend's blocking pool, which `blocking!` names and the linker finds (S17).
  - `net/`, `runtime/`, `task/` with `JoinSet`, `time/sleep.rs`: written here, over the traits.
- `tokio-util/`: package `tokio-util` `0.7.20+shim.1`. `src/` is upstream's, unchanged, and so are the features. `tests/backend.rs` is ours.
- `tokio-rustls/`: package `tokio-rustls` `0.26.6+shim.1`. `src/source.rs` is ours: the traits of a TLS library, and rustls as one. The other files are upstream's, five of them
  patched so that `Stream`, `TlsStream`, `Connect` and `Accept` have the connection as a type parameter, and `TlsConnector` and `TlsAcceptor` the library. `tests/` is upstream's
  but for `tests/source.rs`, which has a toy library.
- `Cargo.toml`: the virtual workspace. `[workspace.dependencies]` names the real `tokio`, which is the backend here.
- `vendor/<crate>/`: upstream's sources, verbatim: tokio 1.55.1, tokio-util 0.7.20 and tokio-rustls 0.26.6, each with a `MANIFEST.toml` of hashes. Not tracked by git.
- `scripts/vendor.py`: fetches those, and checks them. `scripts/copies.py`: which files of the three crates are upstream's, and that they still are.
- `scripts/extract.py`, `scripts/extraction_example.rs`: the generator of the former skeletons. It writes into no crate (`TODO.md`).
- `scripts/format_hook.sh`: formats one `.rs` file of ours.
- `Justfile`: the recipes.

## Interfaces

- `core/`: `backend`, the traits a runtime implements, and the macro `tokio!`.
- `tokio-util/`, `tokio-rustls/`: upstream's API. `tokio_rustls::source` in addition.

## Data and state

A TLS stream owns its transport and its `Session`, which has the buffers of both directions. Nothing is shared between streams but the config, in an `Arc`. The type of the session is
known at compile time: no call goes through a `dyn`, but for the reader and writer that a session is given, since its methods have no type parameters.

## Dependencies

`core/`: `bytes`, `pin-project-lite` (`QA.md`, S10) and `tokio-macros` (S14), each by feature. The other two have upstream's. `syn` is 3 alone (S14).

## Build and run

`just verify` is the gate: the copies, the lints of each feature alone, and the tests; those of `tokio-rustls/` run with each provider, and without one. On a runtime other than the real
tokio the crates are tested in adaptif-gatotkaca-snap: `just test-tokio`, `just test-salvo`, `just test-reqwest`, `just test-web`.
