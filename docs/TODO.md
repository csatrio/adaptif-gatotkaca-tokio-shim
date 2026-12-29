# TODO

Work pending, or to do later: one item per line, with what it waits on.

- Decide what becomes of the generated `tokio/`: `core/` does what it was to do. The user's decision.
- Implement the shim behavior for the target dependency feature set (`QA.md`, S1) through the generated `<Name>Impl`
  traits of `tokio`, `tokio-util` and `tokio-rustls`. Waits on: a plan.
- Add the methods the extractor reports skipped manually to the shim crates (370 tokio, 32 tokio-util and 3
  tokio-rustls methods); see `README.md`, "Skipped methods". Waits on: a plan.
- Extend the extractor to enums/type aliases/traits, the disabled features (`fs`, `process`, `signal`, `macros`,
  `io-std`, tokio-util `codec`/`io`/`net`/`time`/`compat`) and other platforms. Waits on: a plan.
- Evaluate `#[cfg(feature = "...")]` method attributes against each crate's declared features so generated code does
  not carry methods gated on undeclared features (`io-uring` in tokio, `early-data` in tokio-rustls). Waits on: a plan.
