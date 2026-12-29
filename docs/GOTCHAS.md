# GOTCHAS

Crashes, hangs and traps, each with the invariant that prevents it. Add an entry for every one you fix, and list below
the table any invariant or test trap that has no single symptom.

| Symptom | Cause | The invariant that prevents it |
|---|---|---|
| A file lacks the end of what was written to it, though `write_all` returned `Ok` | tokio's `File` takes the bytes and writes them on the blocking pool; a runtime that ends drops what is queued there | `spawn_mandatory_blocking` asks the backend to run it all the same (`HandleImpl`), and runs it itself if the backend drops it. `tests/shim.rs` in adaptif-gatotkaca-snap ends the runtime in each way |
| A dependency overflows the stack in a `poll_...` method, on the shim only | It gives a trait of its own a method that calls tokio's of the same name, as `Self::poll_accept(self, cx)`. Without that one the call finds the trait's, which is itself: it compiles (`tokio-util` with `TcpListener::poll_accept`, `hickory-net` with `UdpSocket::poll_send_to`) | A method of tokio's that a dependent forwards to is there. `just test-salvo` in adaptif-gatotkaca-snap looks for the compiler's warning in every dependency, which cargo hides |
| Upstream's files in `tokio-util/` and `tokio-rustls/` differ in their format | `cargo fmt --all`, also that of another repository with a path to this one, formats them | Format by package or file: `just fmt`. `just check-copies` finds it |
| `just check` fails on a fresh clone, as there is no `vendor/` | Upstream's sources are git-ignored and fetched locally | Run `just vendor-sync`: it creates `vendor/` and fetches all pinned crates |
