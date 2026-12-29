# adaptif-gatotkaca-tokio-shim

A shim for `tokio`, `tokio-rustls` and `tokio-util`.

Status: upstream tokio 1.55.1 is vendored under `vendor/tokio/`, and `scripts/extract.py` generates the `tokio`
crate source under `src/` for the target dependency features on Linux: implementor traits (`<Name>Impl`) and
zero-allocation `&'static dyn` delegating wrappers for the extracted public structs. The crate compiles and exports
the extracted public API skeleton; runtime behavior and the remaining methods/items are not implemented yet.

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

Run `just extract-report vendor/tokio/src` to see what the extractor takes from each upstream file.

## Overrideable files

Generated files that contain generic items this extractor cannot turn into an object-safe trait. Each
generated file carries `// @overrideable`, and the implementor may replace the whole file. Regenerate this
list with `just overrideable-list`.

<!-- overrideable:begin -->
- `src/blocking.rs` — generic struct, generic impl
- `src/fs/file.rs` — generic method
- `src/fs/mocks.rs` — generic struct, generic impl
- `src/future/maybe_done.rs` — generic impl
- `src/future/trace.rs` — generic impl
- `src/future/try_join.rs` — generic struct, generic impl
- `src/io/async_buf_read.rs` — generic impl
- `src/io/async_fd.rs` — generic struct, generic impl
- `src/io/async_read.rs` — generic impl
- `src/io/async_seek.rs` — generic impl
- `src/io/async_write.rs` — generic impl
- `src/io/blocking.rs` — generic struct, generic impl, generic method
- `src/io/bsd/poll_aio.rs` — generic struct, generic impl
- `src/io/join.rs` — generic struct, generic impl
- `src/io/poll_evented.rs` — generic struct, generic impl
- `src/io/read_buf.rs` — generic struct, generic impl
- `src/io/ready.rs` — generic method
- `src/io/seek.rs` — generic struct, generic impl
- `src/io/split.rs` — generic struct, generic impl
- `src/io/stdio_common.rs` — generic struct, generic impl
- `src/io/uring/read.rs` — generic struct, generic impl
- `src/io/util/async_buf_read_ext.rs` — generic impl
- `src/io/util/async_read_ext.rs` — generic impl
- `src/io/util/async_seek_ext.rs` — generic impl
- `src/io/util/async_write_ext.rs` — generic impl
- `src/io/util/buf_reader.rs` — generic struct, generic impl
- `src/io/util/buf_stream.rs` — generic struct, generic impl
- `src/io/util/buf_writer.rs` — generic struct, generic impl
- `src/io/util/chain.rs` — generic struct, generic impl
- `src/io/util/copy.rs` — generic struct, generic impl, generic method
- `src/io/util/copy_buf.rs` — generic struct, generic impl
- `src/io/util/fill_buf.rs` — generic struct, generic impl
- `src/io/util/flush.rs` — generic struct, generic impl
- `src/io/util/lines.rs` — generic struct, generic impl
- `src/io/util/read.rs` — generic struct, generic impl
- `src/io/util/read_buf.rs` — generic struct, generic impl
- `src/io/util/read_exact.rs` — generic struct, generic impl
- `src/io/util/read_line.rs` — generic struct, generic impl
- `src/io/util/read_to_end.rs` — generic struct, generic impl
- `src/io/util/read_to_string.rs` — generic struct, generic impl
- `src/io/util/read_until.rs` — generic struct, generic impl
- `src/io/util/shutdown.rs` — generic struct, generic impl
- `src/io/util/split.rs` — generic struct, generic impl
- `src/io/util/take.rs` — generic struct, generic impl
- `src/io/util/vec_with_initialized.rs` — generic struct, generic impl
- `src/io/util/write.rs` — generic struct, generic impl
- `src/io/util/write_all.rs` — generic struct, generic impl
- `src/io/util/write_all_buf.rs` — generic struct, generic impl
- `src/io/util/write_buf.rs` — generic struct, generic impl
- `src/io/util/write_vectored.rs` — generic struct, generic impl
- `src/loom/std/atomic_usize.rs` — generic method
- `src/loom/std/mutex.rs` — generic struct, generic impl
- `src/loom/std/parking_lot.rs` — generic struct, generic impl, generic method
- `src/loom/std/rwlock.rs` — generic struct, generic impl
- `src/loom/std/unsafe_cell.rs` — generic struct, generic impl
- `src/macros/join.rs` — generic struct, generic impl
- `src/net/addr.rs` — generic impl
- `src/net/tcp/listener.rs` — generic method
- `src/net/tcp/split.rs` — generic struct
- `src/net/tcp/split_owned.rs` — generic method
- `src/net/tcp/stream.rs` — generic method
- `src/net/udp.rs` — generic method
- `src/net/unix/datagram/socket.rs` — generic method
- `src/net/unix/listener.rs` — generic method
- `src/net/unix/pipe.rs` — generic method
- `src/net/unix/split.rs` — generic struct
- `src/net/unix/split_owned.rs` — generic method
- `src/net/unix/stream.rs` — generic method
- `src/net/windows/named_pipe.rs` — generic method
- `src/process/kill.rs` — generic impl
- `src/process/mod.rs` — generic struct, generic impl, generic method
- `src/process/unix/orphan.rs` — generic struct, generic impl
- `src/process/unix/pidfd_reaper.rs` — generic struct, generic impl
- `src/process/unix/reap.rs` — generic struct, generic impl
- `src/runtime/blocking/pool.rs` — generic method
- `src/runtime/blocking/sharded.rs` — generic method
- `src/runtime/blocking/task.rs` — generic struct, generic impl
- `src/runtime/builder.rs` — generic method
- `src/runtime/context/blocking.rs` — generic method
- `src/runtime/context/scoped.rs` — generic struct, generic impl
- `src/runtime/driver/op.rs` — generic struct, generic impl
- `src/runtime/driver.rs` — generic method
- `src/runtime/dump.rs` — generic method
- `src/runtime/event_loop/mod.rs` — generic struct, generic impl, generic method
- `src/runtime/handle.rs` — generic struct, generic method
- `src/runtime/io/driver/uring.rs` — generic method
- `src/runtime/io/registration.rs` — generic method
- `src/runtime/io/scheduled_io.rs` — generic struct
- `src/runtime/jspi.rs` — generic struct
- `src/runtime/local_runtime/runtime.rs` — generic method
- `src/runtime/mod.rs` — generic struct, generic impl
- `src/runtime/park.rs` — generic method
- `src/runtime/runtime.rs` — generic method
- `src/runtime/scheduler/current_thread/event_loop.rs` — generic struct, generic impl, generic method
- `src/runtime/scheduler/current_thread/mod.rs` — generic struct, generic method
- `src/runtime/scheduler/inject/metrics.rs` — generic impl
- `src/runtime/scheduler/inject/pop.rs` — generic struct, generic impl
- `src/runtime/scheduler/inject/rt_multi_thread.rs` — generic impl
- `src/runtime/scheduler/inject/shared.rs` — generic struct, generic impl
- `src/runtime/scheduler/inject/synced.rs` — generic method
- `src/runtime/scheduler/inject.rs` — generic struct, generic impl
- `src/runtime/scheduler/mod.rs` — generic method
- `src/runtime/scheduler/multi_thread/handle.rs` — generic method
- `src/runtime/scheduler/multi_thread/mod.rs` — generic method
- `src/runtime/scheduler/multi_thread/overflow.rs` — generic impl
- `src/runtime/scheduler/multi_thread/queue.rs` — generic struct, generic impl
- `src/runtime/scheduler/multi_thread/worker.rs` — generic method
- `src/runtime/task/core.rs` — generic struct, generic impl, generic method
- `src/runtime/task/harness.rs` — generic struct, generic impl
- `src/runtime/task/join.rs` — generic struct, generic impl
- `src/runtime/task/list.rs` — generic struct, generic impl
- `src/runtime/task/mod.rs` — generic struct, generic impl
- `src/runtime/task/raw.rs` — generic struct, generic impl, generic method
- `src/runtime/task/state.rs` — generic method
- `src/runtime/task/trace/mod.rs` — generic struct, generic impl, generic method
- `src/runtime/task/trace/tree.rs` — generic method
- `src/runtime/task/waker.rs` — generic struct, generic impl
- `src/runtime/task_hooks.rs` — generic struct, generic impl
- `src/runtime/tests/loom_multi_thread.rs` — generic struct, generic impl
- `src/runtime/tests/loom_oneshot.rs` — generic struct, generic impl
- `src/runtime/tests/task.rs` — generic method
- `src/runtime/time_alt/context.rs` — generic impl
- `src/signal/registry.rs` — generic struct, generic impl
- `src/signal/reusable_box.rs` — generic struct, generic impl
- `src/sync/batch_semaphore.rs` — generic struct, generic impl
- `src/sync/broadcast.rs` — generic struct, generic impl
- `src/sync/mpsc/block.rs` — generic struct, generic impl
- `src/sync/mpsc/bounded.rs` — generic struct, generic impl
- `src/sync/mpsc/chan.rs` — generic struct, generic impl
- `src/sync/mpsc/error.rs` — generic struct, generic impl
- `src/sync/mpsc/list.rs` — generic struct, generic impl
- `src/sync/mpsc/unbounded.rs` — generic struct, generic impl
- `src/sync/mutex.rs` — generic struct, generic impl
- `src/sync/notify.rs` — generic struct, generic impl, generic method
- `src/sync/once_cell.rs` — generic struct, generic impl
- `src/sync/oneshot.rs` — generic struct, generic impl, generic method
- `src/sync/rwlock/owned_read_guard.rs` — generic struct, generic impl
- `src/sync/rwlock/owned_write_guard.rs` — generic struct, generic impl
- `src/sync/rwlock/owned_write_guard_mapped.rs` — generic struct, generic impl
- `src/sync/rwlock/read_guard.rs` — generic struct, generic impl
- `src/sync/rwlock/write_guard.rs` — generic struct, generic impl
- `src/sync/rwlock/write_guard_mapped.rs` — generic struct, generic impl
- `src/sync/rwlock.rs` — generic struct, generic impl
- `src/sync/semaphore.rs` — generic struct, generic impl
- `src/sync/set_once.rs` — generic struct, generic impl
- `src/sync/task/atomic_waker.rs` — generic method
- `src/sync/tests/loom_oneshot.rs` — generic struct, generic impl
- `src/sync/watch.rs` — generic struct, generic impl
- `src/task/builder.rs` — generic struct, generic impl
- `src/task/coop/mod.rs` — generic struct, generic impl
- `src/task/coop/unconstrained.rs` — generic struct, generic impl
- `src/task/join_set.rs` — generic struct, generic impl
- `src/task/local.rs` — generic struct, generic impl, generic method
- `src/task/task_local.rs` — generic struct, generic impl
- `src/time/timeout.rs` — generic struct, generic impl
- `src/util/atomic_cell.rs` — generic struct, generic impl
- `src/util/cacheline.rs` — generic struct, generic impl
- `src/util/idle_notified_set.rs` — generic struct, generic impl
- `src/util/linked_list.rs` — generic struct, generic impl
- `src/util/ptr_expose.rs` — generic struct, generic impl
- `src/util/rc_cell.rs` — generic struct, generic impl
- `src/util/sharded_list.rs` — generic struct, generic impl
- `src/util/sync_wrapper.rs` — generic struct, generic impl
- `src/util/trace.rs` — generic struct, generic impl
- `src/util/try_lock.rs` — generic struct, generic impl
- `src/util/wake.rs` — generic struct, generic impl
<!-- overrideable:end -->
