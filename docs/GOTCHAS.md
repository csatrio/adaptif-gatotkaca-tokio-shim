# GOTCHAS

Crashes, hangs and traps, each with the invariant that prevents it. Add an entry for every one you fix, and list below
the table any invariant or test trap that has no single symptom.

| Symptom | Cause | The invariant that prevents it |
|---|---|---|
| Generated `tokio::sync::Notify` missing after adding an inner attribute at the top of an upstream file | The parser consumed `#![...]` then skipped the following `cfg_sync!` block instead of descending into it | Transparent macro dispatch runs before and after item prefixes, so `cfg_*!` and `pin_project!` bodies are parsed even after attributes |
| Clippy rejects generated trait methods with `wrong_self_convention` or `mut_from_ref` | Trait methods take `&self` for the shared `&'static dyn`, while wrapper methods keep `self`/`&mut self` | The generated crate root allows those structural lints; wrapper signatures stay upstream's |
