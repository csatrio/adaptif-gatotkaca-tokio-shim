# TODO

Work pending, or to do later: one item per line, with what it waits on.

- Implement the shim for the target dependency feature set (`QA.md`, S1). Waits on: a plan.
- Write the extraction pass that turns the vendored tokio structs and methods into implementor-filled traits and
  delegating wrappers (`src/examples/extraction.rs`). Waits on: the vendoring script being in place.
