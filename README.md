# adaptif-gatotkaca-tokio-shim

## `core/`: tokio's API for a runtime of your own

The crate `adaptif-gatotkaca-tokio-shim` in `core/` is the part that **works**: tokio's `io` and `sync`, and `net`, `time`, `task`, `runtime` and
`fs` (reading only) generic over a runtime, each as far as `gatotkaca-web` and `reqwest` need it: no `sync::Mutex`, `broadcast` or `Barrier`, for one. It knows no runtime, so there is no circle of dependencies:

```text
application ──> tokio (the runtime's crate of that name) ──> adaptif-gatotkaca-tokio-shim
                              └───────────────────────────> the runtime
```

A runtime brings a crate named `tokio` that applications patch in. In it one type, a handle to the runtime, implements the traits of `backend`
(`CoopImpl`, `HandleImpl`, `TimeImpl`, `NetImpl`, `FsImpl`), and one line writes tokio's modules:

```rust
adaptif_gatotkaca_tokio_shim::tokio!(crate::Backend);
```

`tokio-shim/` of [adaptif-gatotkaca-snap](https://github.com/csatrio/adaptif-gatotkaca-snap) is the example, some 500 lines. On it pass 397 of tokio's own
tests and the test suite of `gatotkaca-web`. An application then needs only `[patch.crates-io] tokio = ...`, and no call at its start.

Calls are dispatched statically: nothing is boxed for a socket or a timer, and dropping a socket closes it. The budget that `mpsc` or `duplex` take from is joined by the
linker, since they have no runtime in their type; a program without one does not link. There are no macros but `pin!`, and what is missing is an error of the compiler.

The rest of this document is about the three generated packages, which are still skeletons.

## The generated packages

A dependency-free workspace of three shim packages for the target dependency set of `tokio`, `tokio-util` and
`tokio-rustls`:

| Package | Version | Library name | Declared Cargo features |
|---|---|---|---|
| `tokio` | `1.55.1+shim.0` | `tokio` | `default = []`, `io-util`, `net`, `rt`, `rt-multi-thread = ["rt"]`, `sync`, `time` |
| `tokio-util` | `0.7.20+shim.0` | `tokio_util` | `default = []`, `rt` |
| `tokio-rustls` | `0.26.6+shim.0` | `tokio_rustls` | `default = []`, `ring` |

The packages are **not published**: every member has `publish = false`, and the package names belong to the upstream
projects on crates.io. They are meant to be consumed through Cargo's `[patch.crates-io]` table from this Git
repository or a local path.

Status: upstream `tokio` 1.55.1, `tokio-util` 0.7.20 and `tokio-rustls` 0.26.6 are vendored locally under `vendor/`
(git-ignored; run `just vendor-sync` to create and fill it). `scripts/extract.py` generates the three shim crates
under `tokio/`, `tokio-util/` and `tokio-rustls/` for the target dependency features on Linux: implementor traits
(`<Name>Impl`) and zero-allocation `&'static dyn` delegating wrappers for the extracted public structs. The crates
compile and export the extracted public API **skeleton**; runtime behavior is not implemented yet, and the generated
trait implementations and free functions are compiling `unimplemented!()` stubs.

## Target dependency set

The shim serves this dependency set (`docs/QA.md`, S1):

```toml
tokio = { version = "1.55", default-features = false, features = ["io-util", "net", "rt-multi-thread", "time"] }
tokio-rustls = { version = "0.26", default-features = false, features = ["ring"] }
tokio-util = { version = "0.7", default-features = false, features = ["rt"] }
```

`tokio` also declares `rt` (which `rt-multi-thread` enables) and `sync` (requested transitively and needed by the
generated `tokio::sync` and `tokio::task` modules). All declared features are empty: they exist so Cargo can resolve
requests from dependents without dropping the patch, not to gate implementations.

Features of upstream crates that are not in the target set (`fs`, `process`, `signal`, `macros`, `io-std`,
`tokio-util`'s `codec`/`io`/`net`/`time`/`compat`, and the other TLS providers) are intentionally not declared. A
dependent that asks the shim's package name for an undeclared feature makes Cargo fall back to the registry package
with a warning; keep the dependency tree on the target set or add the feature and its implementation.

## Using the shims

### Patch with a local checkout

```toml
[patch.crates-io]
tokio = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio" }
tokio-util = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio-util" }
tokio-rustls = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio-rustls" }
```

### Patch from Git

```toml
[patch.crates-io]
tokio = { git = "https://github.com/csatrio/adaptif-gatotkaca-tokio-shim", tag = "<release-tag>" }
tokio-util = { git = "https://github.com/csatrio/adaptif-gatotkaca-tokio-shim", tag = "<release-tag>" }
tokio-rustls = { git = "https://github.com/csatrio/adaptif-gatotkaca-tokio-shim", tag = "<release-tag>" }
```

Use the **same revision** (`tag`, `rev`, or `branch`) for all three entries. The repository is a workspace; Cargo
finds the package named `tokio`, `tokio-util` or `tokio-rustls` in it by package name, and a patch is applied to both
direct and transitive dependencies that request those names.

After adding or changing a patch, refresh an existing lock file and confirm that the patch is actually used:

```sh
cargo update -p tokio -p tokio-util -p tokio-rustls
cargo tree -i tokio
cargo tree -i tokio-util
cargo tree -i tokio-rustls
```

The tree must show the path or Git source and versions ending in `+shim.0`. Cargo only **warns** when a patch is
unused; the warning means that a package name did not match, the requested version did not match, or a dependent
requested a feature the shim does not declare.

### What can and cannot be patched

Cargo matches `[patch.crates-io]` entries by **package name**, and packages on crates.io have globally unique names:

- `tokio`, `tokio-util` and `tokio-rustls` cannot be published to crates.io; those names already belong to upstream.
- A single crate named `adaptif-gatotkaca-tokio-shim` with features that select which shim to build cannot replace
  them: one package cannot have three package names, and a patch keyed by `tokio` only accepts a package named
  `tokio`.
- Three crates named `adaptif-gatotkaca-tokio`, `adaptif-gatotkaca-tokio-util` and
  `adaptif-gatotkaca-tokio-rustls` can be published and used as **direct** dependencies (their `[lib]` names can be
  `tokio`, `tokio_util` and `tokio_rustls`), but they cannot satisfy transitive dependencies such as `reqwest`,
  `hyper`, `h2` or any other crate whose manifest asks for package `tokio`. Renaming a direct dependency or setting
  `[lib] name = "tokio"` does not change Cargo's package-name matching for `[patch.crates-io]`.

Therefore keep the package names `tokio`, `tokio-util` and `tokio-rustls` and distribute them by Git or path with
`publish = false`.

## Crate features and generated surface

Each crate's files under `<crate>/src/` are generated from the vendored source for the target features on Linux.
They contain the public structs and module tree from upstream, with re-exports that target generated structs. The
generated source mirrors the upstream API paths, but only the items the extractor can shim are present; see
[Limitations and current coverage](#limitations-and-current-coverage).

### `tokio` (`tokio/`)

- **Cargo features:** `io-util`, `net`, `rt`, `rt-multi-thread` (enables `rt`), `sync`, `time`; none are default.
- **Generated modules and wrapper structs:**
  - `tokio::future`: re-export of `std::future::Future`.
  - `tokio::io`, `tokio::io::util`, and `tokio::io::util::{empty, mem, repeat, sink}`: `Empty`, `DuplexStream`,
    `SimplexStream`, `Repeat`, `Sink`; re-exports `std::io::{Error, ErrorKind, Result, SeekFrom}`.
  - `tokio::net` and `tokio::net::{tcp, udp, unix}`: `TcpListener`, `TcpSocket`, `TcpStream`, `UdpSocket`,
    `OwnedReadHalf`, `OwnedWriteHalf` (TCP and Unix variants), `UnixDatagram`, `UnixListener`, `UnixSocket`,
    `UnixStream`, `Permissions`, `OpenOptions`, `Sender`, `Receiver`, `UCred`.
  - `tokio::runtime` and its submodules (`builder`, `event_loop`, `handle`, `local_runtime`, `runtime`, `task`,
    `task::trace`): `Builder`, `Handle`, `TryCurrentError`, `LocalOptions`, `LocalRuntime`, `Runtime`,
    `EventLoop`, `LocalEventLoop`, `Unparker`, `AbortHandle`, `JoinError`, `TraceMeta`, `RngSeed`.
  - `tokio::sync` and `tokio::sync::{barrier, notify, semaphore}`: `Barrier`, `Notify`, `OwnedNotified`,
    `Semaphore`, `OwnedSemaphorePermit`.
  - `tokio::task` and `tokio::task::{local, task_local}`: `LocalSet`, `LocalEnterGuard` (`local`) and `AccessError`
    (`task_local`).
  - `tokio::time` and `tokio::time::{instant, interval, sleep}`: `Instant`, `Interval`, `Sleep`; re-export of
    `std::time::Duration`.
  - `tokio::util::rand`: `RngSeed`.
- **Generated source:** 50 files. Implementor traits live beside their wrappers, for example
  `tokio::time::instant::InstantImpl`, `tokio::runtime::handle::HandleImpl`, `tokio::sync::notify::NotifyImpl` and
  `tokio::net::tcp::stream::TcpStreamImpl`.

### `tokio-util` (`tokio-util/`)

- **Cargo features:** `rt`; not default.
- **Generated modules and wrapper structs:**
  - `tokio_util::sync` and `tokio_util::sync::{cancellation_token, cancellation_token::guard, poll_semaphore}`:
    `CancellationToken`, `WaitForCancellationFutureOwned`, `DropGuard`, `PollSemaphore`.
  - `tokio_util::task` and `tokio_util::task::{spawn_pinned, task_tracker}`: `TaskTracker`, `TaskTrackerToken`,
    `LocalPoolHandle`.
- **Generated source:** 8 files. Example implementor traits: `CancellationTokenImpl`, `DropGuardImpl`,
  `PollSemaphoreImpl`, `TaskTrackerImpl`, `TaskTrackerTokenImpl`, `LocalPoolHandleImpl`.

### `tokio-rustls` (`tokio-rustls/`)

- **Cargo features:** `ring`; not default.
- **Generated modules and wrapper structs:**
  - `tokio_rustls::client`: `TlsConnector`, `TlsConnectorWithAlpn<'c>`, `Connect<IO>`, `FallibleConnect<IO>`,
    `TlsStream<IO>`, plus the generated erasure and placeholder types described below.
  - `tokio_rustls::server`: `TlsAcceptor`, `LazyConfigAcceptor<IO>`, `StartHandshake<IO>`, `Accept<IO>`,
    `FallibleAccept<IO>`, `TlsStream<IO>`, plus erasure and placeholder types.
  - Crate-root re-exports: `Connect`, `FallibleConnect`, `TlsConnector`, `TlsConnectorWithAlpn`, `Accept`,
    `FallibleAccept`, `LazyConfigAcceptor`, `StartHandshake`, `TlsAcceptor`.
- **Generated source:** 3 files (`lib.rs`, `client.rs`, `server.rs`). Example implementor traits:
  `TlsConnectorImpl`, `TlsConnectorWithAlpnImpl`, `ConnectImpl`, `FallibleConnectImpl`, `TlsStreamImpl`,
  `TlsAcceptorImpl`, `LazyConfigAcceptorImpl`, `StartHandshakeImpl`, `AcceptImpl`, `FallibleAcceptImpl`.

All three crates have no dependencies and never depend on `tokio`, `tokio-util`, `tokio-rustls`, `mio`, `rustls`,
`ring`, or another upstream-only crate.

## Implementing the `<Name>Impl` traits

The generated API uses one wrapper struct and one implementor trait per extracted struct:

```text
upstream struct Name           ->  generated wrapper struct Name
upstream instance methods      ->  generated trait NameImpl: Send + Sync
                                    generated wrapper methods delegating to &'static dyn NameImpl
```

A wrapper holds only the shared implementation pointer:

```rust
pub trait InstantImpl: Send + Sync {
    fn into_std(&self) -> std::time::Instant;
    fn duration_since(&self, earlier: Instant) -> Duration;
    // ...
}

pub struct Instant {
    implementation: &'static dyn InstantImpl,
}

impl Instant {
    pub fn construct(implementation: &'static dyn InstantImpl) -> Self {
        Self { implementation }
    }

    #[inline]
    pub fn into_std(self) -> std::time::Instant {
        self.implementation.into_std()
    }
    // ...
}
```

The generated wrapper methods keep upstream's receiver and signature (`self`, `&self`, `&mut self`, generics, where
clauses, attributes such as `#[must_use]` and `#[cfg]`, and visibility), call the corresponding trait method, and
return the result. Trait methods themselves take `&self`, so an implementor that mutates state uses interior
mutability (`Mutex`, atomics, channels, etc.). The implementation must be `Send + Sync` and live for `'static`; a
common setup is one `static` value per runtime, or a value leaked once, passed to `construct`:

```rust
use tokio::runtime::handle::HandleImpl;
use tokio::runtime::Handle;

struct MyHandle;

impl HandleImpl for MyHandle {
    fn name(&self) -> Option<&str> {
        Some("my-runtime")
    }
}

static MY_HANDLE: MyHandle = MyHandle;

fn make_handle() -> Handle {
    Handle::construct(&MY_HANDLE)
}
```

A stateful implementation uses interior mutability because the trait receives `&self`:

```rust
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::notify::NotifyImpl;
use tokio::sync::Notify;

struct CountingNotify {
    calls: AtomicUsize,
}

impl NotifyImpl for CountingNotify {
    fn notify_one(&self) {
        self.calls.fetch_add(1, Ordering::Relaxed);
    }

    fn notify_last(&self) {
        self.calls.fetch_add(1, Ordering::Relaxed);
    }

    fn notify_waiters(&self) {
        self.calls.fetch_add(1, Ordering::Relaxed);
    }
}

static NOTIFY: CountingNotify = CountingNotify { calls: AtomicUsize::new(0) };

fn make_notify() -> Notify {
    Notify::construct(&NOTIFY)
}
```

To implement a trait:

1. Open the generated file under `<crate>/src/` and find `pub trait <Name>Impl: Send + Sync`.
2. Implement every method active on the current target and feature set. Methods with `#[cfg(...)]` in the trait are
   only present when that configuration is active; match the condition in the implementation.
3. Keep the implementation type `Send + Sync` and `'static`; use interior mutability for mutable state.
4. Pass a `&'static dyn <Name>Impl` to `<Name>::construct`; the wrapper's public methods then dispatch to it.

Some generated traits are empty (`BarrierImpl`, `EmptyImpl`, `RngSeedImpl`, `FallibleAcceptImpl`, etc.) because the
extractor found no supported instance methods for that struct; those wrappers still have `construct` and can be used
as type placeholders until their implementations are written.

**Current wrapper limitation:** the generated wrapper contains no per-instance fields other than the implementation
pointer (and `PhantomData` for generic parameters). `construct` does not take an instance payload. This is enough for
shared runtime/global implementations and for the API skeleton, but a stateful value such as a concrete `Instant` or
an open `TcpStream` needs additional state storage or a hand-written replacement of an `@overrideable` file. The
generated wrappers are not yet a complete behavioral shim.

## `tokio-rustls` advanced extraction details

`tokio-rustls` uses the extractor's advanced mode (`docs/QA.md`, S7), which also shims generic and tuple structs,
generic inherent methods, trait impls and top-level functions while keeping the crate dependency-free.

### Erasure helpers

Generic wrapper structs carry `PhantomData` and wrappers for `IO` erase it through `dyn Any` / `ErasedValue`:

- `TlsConnectorWithAlpn<'c>` carries `PhantomData<&'c ()>`.
- `Connect<IO>`, `FallibleConnect<IO>`, `LazyConfigAcceptor<IO>`, `StartHandshake<IO>` and `TlsStream<IO>` carry
  `PhantomData<IO>`.
- Trait methods returning a wrapper with a generic parameter return `&'static dyn <Other>Impl` instead of a generic
  trait object (for example `TlsConnectorImpl::connect` returns `&'static dyn ConnectImpl`). An implementor must
  therefore provide `'static` trait-object implementations for chained results.
- Stream arguments to generic methods use `ErasedValue<'_>` (`pub fn new<T>(&'a mut T) -> Self`), and callbacks
  `FnOnce(&mut ClientConnection)` / `FnOnce(&mut ServerConnection)` use the `ErasedFnOnce` trait and
  `ErasedFnOnceAdapter<F>`.
- Methods that return a reference to the erased `IO` use `Option<&dyn Any>`/`Option<&mut dyn Any>` (or tuple forms);
  the wrapper downcasts them with `downcast_ref::<IO>()`, `downcast_mut::<IO>()`, or `Box<dyn Any>::downcast::<IO>()`
  and panics with `"wrong erased type"` if the concrete type does not match.
- The generated `ErasedValue` currently exposes only `new` and keeps its pointer private; the erasure helpers are
  part of the API skeleton and do not yet provide a public way to recover the concrete stream type inside an
  implementor.

### Placeholder upstream types and traits

To avoid dependencies on `rustls`, `tokio` and other upstream crates, unresolved signature types and traits become
local placeholder definitions in the generated module:

- `client.rs` placeholders: `ClientConfig`, `ClientConnection`, `MidHandshake`, `RawSocket`, `ReadBuf<'a>`,
  `ServerName<'a>`, `Stream<T0, T1>`, `TlsState`; traits `AsRawSocket`, `AsyncBufRead`, `AsyncRead`, `AsyncWrite`,
  `IoSession`.
- `server.rs` placeholders: `Accepted`, `Acceptor`, `ClientHello<'a>`, `MidHandshake`, `RawSocket`, `ReadBuf<'a>`,
  `ServerConfig`, `ServerConnection`, `Stream`, `SyncReadAdapter`, `SyncWriteAdapter`, `TlsState`; traits
  `AsRawSocket`, `AsyncBufRead`, `AsyncRead`, `AsyncWrite`, `IoSession`.

These placeholders are markers (`PhantomData`/unit structs) and the placeholder traits are **not** the real
`tokio::io` or `rustls` traits. Code that needs those real types must be implemented as part of the shim work; the
placeholder names only keep the generated signatures compiling without forbidden dependencies.

### Trait implementations and free functions

In advanced mode, wrapper trait impls and top-level functions are emitted with compiling stubs. In
`tokio-rustls/src/client.rs` they are:

- `From<Arc<ClientConfig>> for TlsConnector`
- `Future` for `Connect<IO>` and `FallibleConnect<IO>`
- `IoSession`, `AsyncRead`, `AsyncBufRead`, `AsyncWrite`, `AsRawFd` and `AsRawSocket` for `TlsStream<IO>`
- free function `poll_handle_early_data` (under the upstream `early-data` gate)

In `tokio-rustls/src/server.rs` they are:

- `From<Arc<ServerConfig>> for TlsAcceptor`
- `Future` for `LazyConfigAcceptor<IO>`, `Accept<IO>` and `FallibleAccept<IO>`
- `IoSession`, `AsyncRead`, `AsyncBufRead`, `AsyncWrite`, `AsRawFd` and `AsRawSocket` for `TlsStream<IO>`

These bodies currently contain `unimplemented!()` and are not wired to a `<Name>Impl` trait; implementing them
requires changing the extractor or adding hand-written code through the overrideable/replacement path. The advanced
extractor preserves upstream signatures: `client.rs` has all 32 upstream functions (15 inherent methods, 16
trait-impl methods, 1 free function); `server.rs` has 29 of 32, still skipping `LazyConfigAcceptor::new`,
`StartHandshake::from_parts` (associated functions) and `StartHandshake::client_hello` (inline `rustls::` path).

## Overrideable files

Some legacy-mode files contain generic items this extractor cannot turn into an object-safe trait. Each generated
file carries `// @overrideable`, and the implementor may replace the whole file. Regenerate this list with
`just overrideable-list`.

<!-- overrideable:begin -->
- `tokio-util/src/sync/cancellation_token.rs` — generic struct, generic impl, generic method
- `tokio-util/src/task/spawn_pinned.rs` — generic method
- `tokio-util/src/task/task_tracker.rs` — generic struct, generic impl, generic method
- `tokio/src/net/tcp/listener.rs` — generic method
- `tokio/src/net/tcp/split_owned.rs` — generic method
- `tokio/src/net/tcp/stream.rs` — generic method
- `tokio/src/net/udp.rs` — generic method
- `tokio/src/net/unix/datagram/socket.rs` — generic method
- `tokio/src/net/unix/listener.rs` — generic method
- `tokio/src/net/unix/pipe.rs` — generic method
- `tokio/src/net/unix/split_owned.rs` — generic method
- `tokio/src/net/unix/stream.rs` — generic method
- `tokio/src/runtime/builder.rs` — generic method
- `tokio/src/runtime/event_loop/mod.rs` — generic struct, generic impl, generic method
- `tokio/src/runtime/handle.rs` — generic struct, generic method
- `tokio/src/runtime/local_runtime/runtime.rs` — generic method
- `tokio/src/runtime/mod.rs` — generic struct, generic impl, generic method
- `tokio/src/runtime/runtime.rs` — generic method
- `tokio/src/runtime/task/mod.rs` — generic struct, generic impl, generic method
- `tokio/src/runtime/task/trace/mod.rs` — generic struct, generic impl, generic method
- `tokio/src/sync/notify.rs` — generic struct, generic impl, generic method
- `tokio/src/sync/semaphore.rs` — generic struct, generic impl
- `tokio/src/task/local.rs` — generic struct, generic impl, generic method
- `tokio/src/task/task_local.rs` — generic struct, generic impl, generic method
<!-- overrideable:end -->

## Skipped methods

Methods `scripts/extract.py` reports as skipped are not generated; they are handled manually rather than by extending
the extractor for individual cases. The extractor report
(`just extract-report vendor/tokio/src vendor/tokio-util/src vendor/tokio-rustls/src`, or `just generate` with
`--report`) is the working list, and `docs/TODO.md` tracks the remaining totals.

The current extraction reports 370 skipped methods for `tokio`, 32 for `tokio-util` and 3 for `tokio-rustls`. Reasons
include associated functions without a receiver, generic/async methods in legacy mode, signature types the
extractor cannot resolve, and the three `tokio-rustls` server items listed above. Some traits and wrappers in the
generated API are therefore smaller than their upstream counterparts (for example, several `tokio` traits are not
extracted at all in legacy mode; `tokio::io` re-exports `std::io` items and only the `util` wrappers that were
extracted).

## Limitations and current coverage

- Runtime behavior is not implemented. Generated `<Name>Impl` methods delegate to implementor traits; generated
  trait impls and free functions in `tokio-rustls` are `unimplemented!()` stubs.
- `tokio` and `tokio-util` use legacy extraction: only non-generic public braced/tuple-compatible structs and
  inherent instance methods supported by the extractor are shimmed. Generic items and skipped methods are listed
  above; enums, type aliases, traits, associated functions and async methods are not extracted.
- `tokio-rustls` uses advanced extraction for generic/tuple structs, generic methods, trait impls and free
  functions; unresolved upstream types are local placeholders rather than real `tokio`/`rustls` types.
- Generated wrapper structs currently hold only a static implementation pointer (plus `PhantomData`); per-instance
  state must be added manually or by replacing an `@overrideable` file.
- Generated code may retain upstream `#[cfg(feature = "...")]` method attributes for features not declared by the
  shim (for example `early-data` in `tokio-rustls`). The generated crate roots allow `unexpected_cfgs`, and those
  conditions evaluate false under the target feature set; evaluating features systematically is tracked in
  `docs/TODO.md`.
- Only Linux is targeted by the generated output; target-gated methods (such as Unix-only socket methods) are
  emitted according to their upstream `#[cfg]` attributes and compile only on matching platforms.
- The smoke tests in each crate only check that the generated public type paths exist; they do not exercise
  runtime behavior.

## Developing

Rules for working in this repository are in `AGENTS.md`; the documents are indexed in `docs/README.md`.

A fresh clone has no `vendor/` directory because upstream sources are git-ignored. Populate it and inspect what the
extractor takes from each upstream file:

```sh
just vendor-sync
just extract-report vendor/tokio/src vendor/tokio-util/src vendor/tokio-rustls/src
```

Generated source under `<crate>/src/` is never edited by hand: change `scripts/extract.py`, run `just generate`, and
commit the regenerated files together with the extractor change. `just check-generated` fails when the generated
source or `GENERATED.toml` hashes drift. Other useful recipes:

| Task | Command |
|---|---|
| Sync pinned upstream sources | `just vendor-sync [crate]` |
| Verify vendored files against their manifests | `just check-vendor` |
| Run the extractor self-test | `just check-extract` |
| Regenerate all shim crate sources | `just generate` |
| Check generated sources match the extractor | `just check-generated` |
| Refresh the Overrideable files list | `just overrideable-list` |
| Format, lint and run all checks/tests | `just verify` |

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.

The generated shim sources are extracted from tokio, tokio-util and tokio-rustls; their copyright notices are in
[NOTICE](./NOTICE).

Copyright © 2026 [PT Adaptif Sinergi Dinamis](https://adaptif.co.id/).
