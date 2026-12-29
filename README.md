# adaptif-gatotkaca-tokio-shim

A shim for `tokio`, `tokio-rustls` and `tokio-util`.

Status: upstream `tokio` 1.55.1, `tokio-util` 0.7.20 and `tokio-rustls` 0.26.6 are vendored locally under `vendor/`
(git-ignored; run `just vendor-sync` to create and fill it), and `scripts/extract.py` generates the three shim crates
under `tokio/`, `tokio-util/` and `tokio-rustls/` for the target
dependency features on Linux: implementor traits (`<Name>Impl`) and zero-allocation `&'static dyn` delegating wrappers
for the extracted public structs. The crates compile and export the extracted public API skeleton; runtime behavior and
the remaining methods/items are not implemented yet.

The repository is a Cargo workspace of three packages, none published: `tokio` `1.55.1+shim.0`, `tokio-util`
`0.7.20+shim.0` and `tokio-rustls` `0.26.6+shim.0`. Dependents replace the registry crates through cargo's patch
table:

```toml
[patch.crates-io]
tokio = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio" }
tokio-rustls = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio-rustls" }
tokio-util = { path = "path/to/adaptif-gatotkaca-tokio-shim/tokio-util" }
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

Run `just vendor-sync` first to populate the git-ignored `vendor/` directory, then
`just extract-report vendor/tokio/src vendor/tokio-util/src vendor/tokio-rustls/src` to see what the extractor takes
from each upstream file.

## Skipped methods

Methods `scripts/extract.py` reports as skipped are not generated; they are handled manually rather than by extending
the extractor for individual cases. The extractor report (`just extract-report vendor/tokio/src vendor/tokio-util/src
vendor/tokio-rustls/src`, or `just generate` with `--report`) is the working list, and `docs/TODO.md` tracks the
remaining totals.

## Overrideable files

Generated files that contain generic items this extractor cannot turn into an object-safe trait. Each
generated file carries `// @overrideable`, and the implementor may replace the whole file. Regenerate this
list with `just overrideable-list`.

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
