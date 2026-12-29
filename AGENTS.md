# Precedence

A request from the user in the conversation wins over this file. Where the user asks for something this file forbids or
restricts, do what the user asked and say which rule was set aside. This file wins over any skills. Each language or
module folder has its own `AGENTS.md`, which adds that folder's rules; where it and this file differ, the folder's file
wins for work inside that folder. Rust is the only language here and lives at the repository root, so its rules are in
this file.

**Conflicts.** When two instructions, rules or documents disagree and the order above does not settle it (two documents,
a rule and the code, a rule and what the task needs), do not follow the first one you read and do not pick silently.
Resolve it rationally: find which is more specific to the work, which is newer, and which has a recorded reason (the
`QA.md` or `docs/QA.md`); apply that one and say in a line which you set aside and why. When the reasons are equal, or
the choice would change a decision the user made, ask the user as a clickable question, recommended option first. A
document of ours that lost because it had gone stale is corrected in the same change.

# Description

`adaptif-gatotkaca-tokio-shim`: a Rust workspace that shims `tokio`, `tokio-rustls` and `tokio-util` for the target
dependency feature set recorded in `docs/QA.md` (S1): `tokio` 1.55 with `io-util`, `net`, `rt-multi-thread` and `time`;
`tokio-rustls` 0.26 with `ring`; `tokio-util` 0.7 with `rt` (all `default-features = false`). Each member package is
named for its upstream crate and versioned with `+shim.0` metadata (`tokio` `1.55.1+shim.0`, `tokio-util`
`0.7.20+shim.0`, `tokio-rustls` `0.26.6+shim.0`), so dependents replace the registry crates through
`[patch.crates-io]` (`docs/QA.md`, S2, S5). Rust is the only language and lives in the workspace at the repository
root (`Cargo.toml`, members `tokio/`, `tokio-util/`, `tokio-rustls/`); `just` runs the checks for all of it. Upstream
sources are vendored verbatim under `vendor/<crate>/` by `scripts/vendor.py` (`vendor/` is git-ignored and untracked;
`just vendor-sync` creates the directory and fetches the pinned sources, `docs/QA.md`, S6); `scripts/extract.py` turns supported
vendored structs and methods into implementor traits and zero-allocation delegating wrappers and generates each
member crate's source under `<crate>/src/` (checked by `just check-generated`). The crates compile and export the
extracted public API skeleton; their behavior is not implemented yet. `README.md` says what the workspace offers;
this file says how to develop it.

## Taking a request

Identify the context, the goal, the constraints (scope, limits, preferences) and the acceptance criteria. Do not invent
requirements; ask when ambiguity changes the implementation.

## Docs

Design documents live in `docs/` (index: `docs/README.md`). Read them before an architectural change, and update them in
the same change as any design decision or code change.

- There is one language and one workspace of three crates, so the documents are flat directly in `docs/` rather than
  under `docs/<module>/` (user decision, 2026-12-29). They cover the whole workspace:
  - `ARCHITECTURE.md`: the workspace as built, now.
  - `GOTCHAS.md`: errors and surprises, each with the invariant that prevents it.
  - `QA.md`: the design decisions that hold now, each with its reason.
  - `TODO.md`: work still pending, one item per line with what it waits on.
  - `CHANGELOG.md`: what the workspace changed, newest first, and the decisions it retired; also the project changelog for
    tags, at `docs/CHANGELOG.md` (never a second one at the root).
  - `NOTES.md`: anything that fits none of the other five.
- History stays out of the other documents: `ARCHITECTURE.md` says what the code is, not which phase or change built
  it. The same change that builds, changes or removes something writes its entry in `CHANGELOG.md`. A `QA.md` entry
  that is replaced or no longer holds is removed from `QA.md` in that change and listed under `Retired decisions` in
  `CHANGELOG.md` (its id, the decision in a line, why it was retired, and the id that replaces it). Ids are never
  reused or renumbered, so a gap in `QA.md` is a retired id.
- Each fact goes in the document that matches it. A crash, hang or surprise gets an entry in `docs/GOTCHAS.md` even
  when it is fixed in passing. `TODO.md` removes an item in the same change that finishes it. `QA.md` logs code and
  design decisions only; repository organisation stays in this file.
- A decision about one piece of work stays in its plan. A code or design decision that outlives the work (a convention
  or a choice later work must follow) gets an entry in `docs/QA.md`.

### Plans

Work gets a plan when it needs a user decision, changes a public interface, or has more than one phase. Other work is
done directly.

- Plans go in `temporary_planning/<topic>.md` at the repository root (create the folder if needed). Git does not track
  it (`.gitignore`), so a plan lives on this machine only. A plan is named in `docs/QA.md` by file name only.
- Before planning, read `docs/ARCHITECTURE.md`, `docs/GOTCHAS.md` and `docs/QA.md`, and the code involved.
- Put each user decision to the user as a clickable question, recommended option first, with its cost.
- Sections, in order: `Status:`; `## Decisions (user Q&A, <date>)` in the user's words; `## Decided here` (your choices,
  each with its reason); `## What the code shows`; `## Design`; `## Phases` (each verifiable, its tests named, ending
  with the gate); `## Risks`; `## Changes to this plan`.
- If the plan holds user decisions, show it and wait for the go. Otherwise start phase one.
- One phase at a time: build it, run the gate, then in the same commit update the phase status and
  `docs/ARCHITECTURE.md`. Close the phase (Rules) before the next.
- If the code contradicts the plan, add a dated entry to "Changes to this plan" first. Ask before changing a user
  decision.
- At the end, set `Status:` to done with the date, check the links in "Docs", and keep the plan.

## Troubleshooting

| Problem | Read |
|---|---|
| A crash, hang or surprise | `docs/GOTCHAS.md` |
| What is still pending | `docs/TODO.md` |
| A decision that is unclear or changed | `docs/QA.md`; a retired one: `docs/CHANGELOG.md` |
| What the workspace changed, and when | `docs/CHANGELOG.md` |
| A build or test problem | Run it through its recipe (`just build`, `just test`) and read the log under `target/test-logs/` |

## Layout

- `core/`: package `adaptif-gatotkaca-tokio-shim`, written by hand: tokio's API without a runtime (`docs/QA.md`, S9 to S12). `backend.rs` has the traits a
  runtime implements, `bind.rs` the macro `tokio!`. Edition 2024. The other three members are generated, and what is said of generated files does not hold for it.
- `scripts/core.py`: which files of `core/` are tokio's, and the check that they still are (`just check-core`).
- `Cargo.toml`: the virtual workspace manifest (`members = ["core", "tokio", "tokio-util", "tokio-rustls"]`) with shared
  `[workspace.package]` and `[workspace.lints]`. Each member has its own `Cargo.toml`, `src/` and `tests/`.
- `tokio/`: package `tokio` `1.55.1+shim.0`; `tokio/src/` is generated by `scripts/extract.py generate` from
  `vendor/tokio/src/` and `tokio/src/GENERATED.toml` records the generated files. Do not edit generated files by
  hand; `tokio/src/examples/extraction.rs` is the hand-written reference example. `tokio/tests/generated_smoke.rs`
  checks the exported public type paths.
- `tokio-util/`: package `tokio-util` `0.7.20+shim.0`; `tokio-util/src/` is generated from `vendor/tokio-util/src/`
  for the `rt` feature, and `tokio-util/tests/generated_smoke.rs` checks the exported public type paths.
- `tokio-rustls/`: package `tokio-rustls` `0.26.6+shim.0`; `tokio-rustls/src/` is generated from
  `vendor/tokio-rustls/src/` for the `ring` feature, and `tokio-rustls/tests/generated_smoke.rs` checks the exported
  public type paths.
- `vendor/tokio/`, `vendor/tokio-util/`, `vendor/tokio-rustls/`: the verbatim upstream source snapshots (tokio
  1.55.1, tokio-util 0.7.20, tokio-rustls 0.26.6) and their `MANIFEST.toml`; managed by `scripts/vendor.py`, never
  edited or formatted by hand. `vendor/` is git-ignored and not tracked; `scripts/vendor.py sync` creates the
  directory when missing and reconstructs every crate from the pins in the script (`docs/QA.md`, S6).
- `scripts/format_hook.sh`: formats one `.rs` file with `rustfmt.toml`; reached by `just format-file <file>`.
- `scripts/vendor.py`: syncs `vendor/<crate>/` from a pinned upstream release, writes its hash manifest and checks it.
- `scripts/extract.py`: extracts instance methods from vendored structs into implementor traits, emits the
  zero-allocation delegating wrappers (`tokio/src/examples/extraction.rs`), generates each member crate's source
  under `<crate>/src/` for the target features and platform, reports unsupported methods, and maintains the
  Overrideable files list in `README.md`. Advanced mode (`tokio-rustls`) shims generic/tuple structs, generic methods,
  trait impls and top-level functions with erased dispatch and placeholder external types/traits; legacy mode keeps
  non-generic extraction.
- `temporary_planning/`: work plans, untracked by git.
- `Justfile`: all recipes (`build`, `fmt`, `check`, `test`, `verify`, `format-file`, shell and watch recipes).
- `rustfmt.toml`, `rust-toolchain.toml`: Rust formatter and pinned toolchain configuration.
- `.editorconfig`, `.gitignore`: repository-wide tooling.
- `LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`: the MIT OR Apache-2.0 license texts, the PT Adaptif Sinergi Dinamis
  copyright notice and the upstream tokio/tokio-util/tokio-rustls notices (`README.md`, "License").
- `README.md`: for users and implementors (what the workspace offers); this file is for whoever develops it. A fact lives
  in one of them, not both.

## Library

This repository is a library: other code depends on it. A change to the public surface gets an entry in
`docs/CHANGELOG.md`, and a change that breaks its users also a decision in `docs/QA.md`.

## Dependencies

- No member crate has a dependency related to `tokio`, `tokio-rustls`, `tokio-util`, or a TLS provider (`rustls`,
  `ring`, `aws-lc-rs`), or any other crate brought only by upstream. Every struct, signature and body generated from
  `vendor/` into `<crate>/src/` carries no such dependency and no type that exists only as an upstream implementation
  detail; their behavior is replaced by the extracted structs and traits (`tokio/src/examples/extraction.rs`) that
  the implementor fills in. `vendor/` is the verbatim upstream reference snapshot and is never compiled into a
  member.
- Versions and features are declared once; shared dependency versions live in `[workspace.dependencies]` of the
  workspace manifest, and a member takes one with `{ workspace = true }` and adds only what is its own (`optional`,
  extra `features`). To change a version, change it in the workspace table, never pin one in a member. Package
  metadata shared by members lives in `[workspace.package]` (S5).
- A new dev-dependency carries a comment on its `Cargo.toml` line saying what std cannot do. Use std first for test
  helpers.

## Build and run

Build with `just build`, and run cargo through a recipe: the `Justfile` sets `RUSTC_WRAPPER=sccache` and, on unix other
than macOS, links with `mold`; a bare `cargo` skips both. Neither is written into any `Cargo.toml` or `.cargo/config.toml`,
where it would leak into cross builds. Another target is checked, never assumed: `cargo xwin check --target
x86_64-pc-windows-msvc` for Windows, and `zig` as the C compiler and linker for other cross targets, with the host's flags
removed (`env -u RUSTFLAGS`). A target that was only checked "builds" or "type-checks"; only a target whose tests ran
"works".

One field of a member manifest: `yq '.package.version' tokio/Cargo.toml`.

## Testing

- Each crate keeps its own tests in its own `tests/`, and a test depends on the crate under test, not on a sibling.
  Test logic that several crates need lives once, in a shared testing crate that the others take as their dev-dependency.
- `just test-rust` is not a separate recipe here: `just test` runs every test of the workspace, watched.
- `just test-watch <filter>` runs one filtered test watched.

### Tests are watched

`just test`, `just test-watch <filter>` and the miri and loom recipes print a `NAG` line each minute and kill a run
after three checks without new progress, or at the tier's total limit. Every test prints `--OK--` or `--KO--` with its
name, and a big one prints `--PROGRESS--` every 15 to 20 seconds; all output is kept under `target/test-logs/`. After a
kill, name the cause before running it again.

### Miri and loom

`just miri-fast` and `just loom-fast` (each takes a filter for one module) run every test outside a module named `full`
under a deadline of three minutes that fails the run: use them after every change to `unsafe` or lock-free code, so a
deadlock is found in the work that introduced it. A run that goes over is split into smaller tests or models, not given
more time. `just miri-full` and `just loom-full` add the `full` modules and start only after the fast tier passes. A
phase that changed `unsafe` or lock-free code is not committed or merged until they pass. After each phase is merged,
`just clean-leftovers` removes what miri and loom built and prints the space left. Add these recipes to `verify` when the
repository has such tests.

## Commands (`just`)

| Task | Command |
|---|---|
| List the recipes | `just --list` |
| Build the workspace | `just build` |
| Format everything | `just fmt` |
| Format check and lint (writes nothing) | `just check` |
| Tests | `just test` |
| One test run, watched | `just test-watch <filter>` |
| Format one file | `just format-file <file>` |
| Shell format check and lint | `just check-shell` |
| Verify vendored files against their manifest | `just check-vendor` |
| Sync pinned upstream sources (all crates without an argument) | `just vendor-sync [crate]` |
| Vendor script self-test | `just vendor-self-test` |
| Extractor self-test (in the gate) | `just check-extract` |
| Report extraction for files or folders | `just extract-report <path>...` |
| Regenerate the README Overrideable files list | `just overrideable-list` |
| Generate the member crate sources under `<crate>/src/` | `just generate` |
| Verify `<crate>/src/` matches the extractor | `just check-generated` |
| **Done gate, before declaring work finished** | `just verify` |

Recipes keep their output short on purpose: read the failure, not the log. Run tools through their recipe so they use the
gate's flags and configuration, unless this file says otherwise.

## Skills

The gatotkaca skills academy is a separate checkout of guidance pages; nothing from it is copied into this repository.
A skill is a page applied in the session you are already in, by reading it: nothing launches it. Find the academy with
`git config --get gatotkaca.academy` (or `$GATOTKACA_ACADEMY`), then `<academy>/scripts/guide.sh skills .` prints which
page fits which kind of change here, with its "use when", and `<academy>/scripts/router.sh <words>` finds the page and
the sections for a task by grep (`router.sh outline <page>` lists a page's sections). Each script has a Python twin beside it (`router.py`, `guide.py`) for
a host without a shell. Read the page when the change matches, before you start, and read the least: the code reviewer
on every change, the one lens that matches what the change touches, and nothing more until a page or the request points
there. A lens is the general page and the page at the same path in this repository's language folder
(`general/<path>.md` with `rust/<path>.md`), read together, one to three pages: the language page holds the traps
the general page cannot name. Run in this repository, `router.sh` searches its languages and prints the two as one
entry, the language page after a `+`.
A request to port, migrate, convert, translate or rewrite an application or a module is the exception to "read the page when
the change matches": read `<academy>/general/modernization/porting.md` first, before any porting work, and follow it.
A request to harden code or to hunt for bugs in rounds is answered the same way by
`<academy>/general/review/hardening-rounds.md`: the rounds, their limit and when they stop are that page's.
A request to put a large third-party library on another runtime or platform by surgery (a shim, a retrofit) is answered
by `<academy>/general/modernization/library-surgery.md`.
This file and the nested `AGENTS.md` files decide the rules; a page says what to look for and never outranks them.

## Tools on this machine

Use these instead of slower or noisier equivalents.

| Need | Use | Instead of |
|---|---|---|
| Search contents | `rg -n 'pattern'`; `rg -l` for names; `rg -c` for counts | `grep -r` |
| Find files | `fd name`; `fd -e <ext>`; `fd -t d` for directories | `find` |
| Part of a file | the read tool with a line range, or `bat -pp -r 40:80 <file>` | the whole file |
| A field of JSON, YAML or TOML | `jq '.<field>' <file>.json`; `yq '.<key>' <file>` | reading the file |
| A directory's shape | `tree -L 2 --gitignore` | `ls -R` |
| What changed | `git --no-pager diff --stat`, then the one diff you need | the whole diff |
| A shell script | `just check-shell` (`shellcheck` and `shfmt -d`) | reading it for mistakes |
| Any workflow | `just <recipe>` | retyping commands |
| Build caches and linker | `sccache`, `mold` (set by the `Justfile`, never written into a manifest) | flags leaking into cross builds |
| Other targets | `zig`, `cargo-xwin`; "builds" or "type-checks" unless its tests ran | "works" claimed for what never ran |

`rg` and `fd` skip what `.gitignore` excludes; add `-uu` / `-u` only to search ignored or hidden files. `fzf` and `delta`
are for a person at a terminal; in scripts use `fzf --filter=<text>` and `git --no-pager`. Language tools are listed in
the sections below.

## Formatting and lint

Rust is the only language and lives in the workspace at the root, so these rules are read before formatting or linting any file here.

- Owner of `*.rs`: `rustfmt` with `rustfmt.toml` (edition 2021, width 140, `use_small_heuristics = "Max"`). Do not
  hand-format.
- Files under `vendor/` are vendored copies of another repository's files: never edit or format them. Change
  `scripts/vendor.py` or the manifest and run `just vendor-sync [crate]`; the directory is untracked and recreated
  from the pinned versions in `scripts/vendor.py`.
- After you edit a file, run `just format-file <file>`; it routes a `.rs` file to `scripts/format_hook.sh` and a `.sh`
  file to `shfmt`. Do not spend a turn on layout. `just fmt` formats everything; `just check` verifies it. Formatting is
  not automatic.
- Each file type has one formatter. Do not add a second formatter for a type that already has one.
- `.editorconfig` is read by shfmt, and their settings must agree.
- Shell is repository-wide: `*.sh` anywhere is formatted with `shfmt -i 4 -ci` (`just fmt-shell`) and checked with
  `shellcheck` (`just check-shell`).
- Files with no formatter (`*.md`, `*.toml`, `Justfile`) are written by hand.
- `cargo clippy -q --all-targets --message-format=short -- -D warnings` (`just check`). Lint levels live in the
  `[lints]` table of `Cargo.toml`, not in attributes spread through the code or flags in a recipe. A warning is an
  error in the gate; a rule silenced on one line carries a comment saying why; a rule changed in the configuration file
  carries the reason as a comment there.
- A design rule clippy cannot state is a small source check in the gate, with an allow marker that must carry a reason.
- Feature sets: clippy and the tests see only the code the selected features compile. Where features gate real code,
  the recipes run once per set that matters; `--all-features` is not a shortcut when features exclude each other.
- A toolchain change is pinned in `rust-toolchain.toml` at the root, with the reason as a comment in that file.

## Rules

- Run `just verify` before saying work is done, and report its real result.
- Commit on the successful completion of each phase, without waiting to be asked (user decision, 2026-12-29); tag and
  push only when asked.
- Never `cargo publish` unless the user explicitly asks: a published version cannot be deleted.
- Before creating any git tag, add its entry to `docs/CHANGELOG.md` (Added, Changed, Fixed or Removed; newest first) and
  commit it, so the entry is in the tagged commit. A tag without an entry is not created.
- Close each phase before starting the next (user decision): merge its branch locally, remove its worktree and branch,
  remove what its checks left (special-run build directories, temporary files outside `temporary_planning/`, running
  processes), and check free space. A red gate or a conflict stops the phase and is reported.
- Every feature the target dependency set asks for must be declared by the shim, even when empty; a feature missing from
  the shim lets cargo quietly use the registry crate (`docs/QA.md`, S1). The shim's own features and the records of
  what each brings are updated in the same change as the code.
- Update the documents in `docs/` in the same change as the code or decision they describe.
- The extractor emits one trait `<Name>Impl` per struct with `&self` receivers and a wrapper holding
  `&'static dyn <Name>Impl`; wrapper methods keep upstream visibility and signatures (`tokio/src/examples/extraction.rs`).
  `tokio-rustls` uses advanced mode (`docs/QA.md`, S7): generic/tuple structs, generic methods, trait impls and
  top-level functions are shimmed with erased dispatch and local placeholder types/traits, and wrapper/trait-impl/
  function signatures match upstream. `tokio` and `tokio-util` use legacy mode: files with generic items carry
  `// @overrideable` and are listed in `README.md`, under "Overrideable files", regenerated by `just overrideable-list`.
- `<crate>/src/` and `<crate>/src/GENERATED.toml` are generated output: never edit them by hand. Change
  `scripts/extract.py`, run `just generate`, and commit the regenerated files together; `just check-generated` is in
  `just check` and fails when they drift. The generator filters each crate to the target dependency features (tokio:
  `io-util`, `net`, `rt-multi-thread`, `time`, plus `sync` requested transitively by `tokio-util`; tokio-util: `rt`;
  tokio-rustls: `ring`) on Linux and reports every method it cannot shim.
- Vendored files under `vendor/` are never edited by hand: change `scripts/vendor.py`, then run
  `just vendor-sync [crate]` (no argument syncs all pinned crates and creates `vendor/` if missing); `just
  check-vendor` is in `just check` and fails on drift.
- `core/`: tokio's own files stay equal to those of `vendor/tokio`. One that must differ goes into `PATCHED` of `scripts/core.py`, with a `// shim:` comment. They are not
  formatted: `#[rustfmt::skip]` at their `mod`. Unsafe code is only in them and in `task/coop.rs`; every other module forbids it.
- `core/`: no waker is called and no value of the caller's is dropped under a lock (`sync/`). Never add an item that compiles and does nothing or something else: a missing
  one is an error of the compiler, which is wanted. It names no runtime, and depends on none.
- A change to `core/` is tested on a runtime too: `just test-tokio` and `just test-web` in `~/rust-dev/adaptif-gatotkaca-snap`.
- No vendored struct keeps an upstream dependency (of the generated crates; `core/` has `bytes` and `pin-project-lite`, S10): generated structs carry no field, parameter or return type from
  `tokio`, `tokio-rustls`, `tokio-util`, a TLS provider or another crate brought only by an upstream implementation
  detail. Those dependencies are replaced by the extracted structs and traits the implementor implements, and no
  member `Cargo.toml` declares any of them either.
