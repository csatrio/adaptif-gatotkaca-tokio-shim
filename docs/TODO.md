# TODO

Work pending, or to do later: one item per line, with what it waits on.

- Implement the shim behavior for the target dependency feature set (`QA.md`, S1) through the generated `<Name>Impl`
  traits of `tokio`, `tokio-util` and `tokio-rustls`. Waits on: a plan.
- Extend the extractor to async, associated-function and generic methods, enums/type aliases/traits, and the disabled
  features (`fs`, `process`, `signal`, `macros`, `io-std`, tokio-util `codec`/`io`/`net`/`time`/`compat`, and
  tokio-rustls generic stream types) and other platforms; 352 tokio, 37 tokio-util and 8 tokio-rustls methods are
  currently reported skipped. Waits on: a plan.
- Evaluate `#[cfg(feature = "...")]` method attributes against each crate's declared features so generated code does
  not carry methods gated on undeclared features (`io-uring` in tokio, `early-data` in tokio-rustls). Waits on: a plan.
