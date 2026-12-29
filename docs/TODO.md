# TODO

Work pending, or to do later: one item per line, with what it waits on.

- Implement the shim behavior for the target dependency feature set (`QA.md`, S1) through the generated `<Name>Impl`
  traits. Waits on: a plan.
- Extend the extractor to async, associated-function and generic methods, enums/type aliases/traits, and the disabled
  features (`fs`, `process`, `signal`, `macros`, `io-std`) and other platforms; 352 tokio methods are currently
  reported skipped. Waits on: a plan.
