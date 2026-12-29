set shell := ["bash", "-euo", "pipefail", "-c"]

# List the recipes.
default:
    @just --list

# sccache and mold are used when installed, and only from here: written into a Cargo.toml or .cargo/config.toml they
# would leak into cross builds. mold: unix except Apple.
export RUSTC_WRAPPER := `command -v sccache || true`
export RUSTFLAGS := if os() == "macos" { "" } else if os_family() == "unix" { `command -v mold >/dev/null && echo "-C link-arg=-fuse-ld=mold" || true` } else { "" }

# Every shell script in the repository, tracked or new: what `just fmt` formats.
own_files := "tokio-rustls/src/source.rs tokio-rustls/tests/source.rs tokio-util/tests/backend.rs"
shell_files := "git ls-files -z --cached --others --exclude-standard -- '*.sh'"

# A recipe that builds for another target starts each command with `env -u RUSTFLAGS`: mold is the host's linker.

# Build the crate.
build:
    cargo build -q

# Format everything of ours: shell scripts, then Rust. Upstream's files keep upstream's format.
fmt: fmt-shell
    cargo fmt -p adaptif-gatotkaca-tokio-shim
    rustfmt {{ own_files }}

# Format check and lint. Writes no source.
check: check-shell check-vendor check-extract check-copies check-core check-util check-rustls
    cargo fmt -p adaptif-gatotkaca-tokio-shim -- --check -l
    rustfmt --check -l {{ own_files }}

# Every test run is watched. A check comes once a minute and prints a NAG line. It kills the run after
# `stall_checks` checks in a row with no new progress, and at a total ceiling however much progress there is.
# Progress is a marker line not seen before (`--OK-- name`, `--KO-- name`, `--PROGRESS-- name counters`) or a test
# libtest reports as done; a line repeated unchanged is not. Passing runs show counts, failing ones everything but
# the passes; the whole output stays in the log under the target directory. A test that declares a longer quiet
# step is run with `just stall_checks=6 test-watch <filter>`.
export nag_seconds := "60"
export stall_checks := "3"

# Miri and loom run in two tiers. The fast tier is every test outside a module named `full`, under a deadline that
# fails the run: run it on every change. The full tier adds the `full` modules and more seeds, and starts only
# after the fast tier passes. An optional filter narrows either to one module. Not part of `verify` until the
# repository has such tests: add `miri-fast` and `loom-fast` to it then.
# They need a nightly toolchain with the miri component, and the loom models behind `cfg(loom)` in tests whose
# path contains `loom`.
fast_deadline := "180"
# The nightly miri runs on. Pin a dated one (`nightly-YYYY-MM-DD`) when the repository adds miri tests, for the same
# reason rust-toolchain.toml pins stable: miri's checks and flags change from one nightly to the next.
nightly := "nightly"
full_deadline := "1800"
miri_flags := "-Zmiri-strict-provenance -Zmiri-symbolic-alignment-check"

# watch <name> <ceiling seconds> <must run a test: 0|1> <command...>
watch := '''
count() { { grep -a -o -E -- "$1" "$2" || true; } | wc -l; }
progress() {
    local marks dots
    marks="$({ grep -a -o -E -- '--(OK|KO|PROGRESS)-- .*' "$1" || true; } | sort -u | wc -l)"
    dots="$({ grep -a -o -E '^[.]+' "$1" || true; } | tr -d '\n' | wc -c)"
    echo $((marks + dots))
}
watch() {
    local name="$1" ceiling="$2" need="$3" dir log pid code=0 start=$SECONDS next now
    local seen=0 quiet=0 checks=0 shown=0 lines stalled=0 ok ko passed
    shift 3
    dir="${CARGO_TARGET_DIR:-target}/test-logs"
    mkdir -p "$dir"
    log="$dir/$name.log"
    : >"$log"
    timeout -k 10 "$ceiling" "$@" >"$log" 2>&1 &
    pid=$!
    # However this script ends, the run does not outlive it.
    trap 'kill -TERM "$pid" 2>/dev/null || true' EXIT
    trap 'exit 130' INT TERM HUP
    next=$((SECONDS + $nag_seconds))
    while kill -0 "$pid" 2>/dev/null; do
        sleep 0.2
        ((SECONDS >= next)) || continue
        next=$((SECONDS + $nag_seconds))
        checks=$((checks + 1))
        now="$(progress "$log")"
        if ((now > seen)); then quiet=0; else quiet=$((quiet + 1)); fi
        seen=$now
        lines="$(wc -l <"$log")"
        { head -n "$lines" "$log" | tail -n +$((shown + 1)) | grep -a -o -E -- '--(KO|PROGRESS)-- .*' || true; } | awk '!again[$0]++' | tail -n 20
        shown=$lines
        echo "NAG   $name: check $checks, $((SECONDS - start)) s, progress $now, quiet $quiet of $stall_checks"
        if ((quiet >= $stall_checks)); then
            stalled=1
            kill -TERM "$pid" 2>/dev/null || true
            break
        fi
    done
    wait "$pid" || code=$?
    trap - EXIT INT TERM HUP
    ok="$(count '--OK-- ' "$log")"
    ko="$(count '--KO-- ' "$log")"
    passed="$({ grep -a -o -E '[0-9]+ passed;' "$log" || true; } | awk '{ n += $1 } END { print n + 0 }')"
    if ((stalled || code != 0 || ko > 0)); then
        sed -E -e '/--PROGRESS-- /d' -e '/--OK-- |^[.]+/ { s/--OK-- .*//; s/^[.]+( [0-9]+\/[0-9]+)?//; /^$/d; }' "$log"
        { grep -a -o -E -- '--PROGRESS-- .*' "$log" || true; } | tail -n 5
    fi
    echo "tests $name: $ok --OK--, $ko --KO--; libtest passed $passed. Log: $log"
    if ((stalled)); then
        echo "FAIL  stalled: no new progress in $stall_checks checks. Name the cause before running it again."
        exit 1
    fi
    if ((code == 124 || code == 137)); then
        echo "FAIL  over the $ceiling s ceiling. A hang is a finding; otherwise split the test or model."
        exit 1
    fi
    ((code == 0)) || exit "$code"
    if ((ko > 0)); then
        echo "FAIL  a --KO-- in a run that passed: a test that never called pass()"
        exit 1
    fi
    if ((need && passed == 0)); then
        echo "FAIL  no test ran"
        exit 1
    fi
}
# Loom reads limits from the environment, and a run they cut short passes.
for variable in $(compgen -e LOOM_ || true); do unset "$variable"; done
'''

# Every test, watched. The build is outside the clock.
test:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    # rustls takes no provider by itself if it has two, so tokio-rustls has a run for each, and one without any.
    others=(-p adaptif-gatotkaca-tokio-shim -p tokio-util --all-features)
    rustls=(-p tokio-rustls --no-default-features --features)
    cargo test -q "${others[@]}" --no-run
    watch test {{ full_deadline }} 1 cargo test -q "${others[@]}"
    for provider in ring aws_lc_rs; do
        cargo test -q "${rustls[@]}" "$provider,early-data,tls12,logging" --no-run
        watch "test-rustls-$provider" {{ full_deadline }} 1 cargo test -q "${rustls[@]}" "$provider,early-data,tls12,logging"
    done
    watch test-rustls-none {{ full_deadline }} 1 cargo test -q "${rustls[@]}" ""

# The tests a filter selects, watched: one big test while it is being written or debugged.
test-watch *filter:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    cargo test -q --no-run
    watch test-watch {{ full_deadline }} 1 cargo test -q {{ filter }}

# Small miri tests. The build is outside the deadline.
miri-fast *filter:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    unset RUSTC_WRAPPER # miri ignores a wrapper, with a warning per build
    export MIRIFLAGS="{{ miri_flags }}"
    cargo +{{ nightly }} miri test -q --tests --no-run
    watch miri-fast {{ fast_deadline }} 1 cargo +{{ nightly }} miri test -q --tests {{ filter }} -- --skip full::

# Every miri test over sixteen seeds, after the small ones pass.
miri-full *filter: (miri-fast filter)
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    unset RUSTC_WRAPPER
    export MIRIFLAGS="{{ miri_flags }} -Zmiri-many-seeds=0..16"
    watch miri-full {{ full_deadline }} 1 cargo +{{ nightly }} miri test -q --tests {{ filter }}

# Small loom models. Their own target directory: `--cfg loom` would rebuild the normal one.
loom-fast filter="loom":
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    export RUSTFLAGS="${RUSTFLAGS:-} --cfg loom"
    unset CARGO_ENCODED_RUSTFLAGS
    cargo test -q --tests --target-dir "${CARGO_TARGET_DIR:-target}/loom" --no-run
    watch loom-fast {{ fast_deadline }} 1 cargo test -q --tests --target-dir "${CARGO_TARGET_DIR:-target}/loom" {{ filter }} -- --skip full::

# Every loom model, after the small ones pass.
loom-full filter="loom": (loom-fast filter)
    #!/usr/bin/env bash
    set -euo pipefail
    {{ watch }}
    export RUSTFLAGS="${RUSTFLAGS:-} --cfg loom"
    unset CARGO_ENCODED_RUSTFLAGS
    watch loom-full {{ full_deadline }} 1 cargo test -q --tests --target-dir "${CARGO_TARGET_DIR:-target}/loom" {{ filter }}

# After a phase is merged, in the main checkout: remove what miri and loom built and the records of worktrees whose
# directory is gone, then show the space left. A removed worktree takes its own target directory with it.
clean-leftovers:
    rm -rf "${CARGO_TARGET_DIR:-target}/miri" "${CARGO_TARGET_DIR:-target}/loom"
    git worktree prune
    df -h . | tail -n 1

# Format one file with the formatter that owns it: *.rs through scripts/format_hook.sh, *.sh with shfmt.
format-file file:
    #!/usr/bin/env bash
    set -euo pipefail
    f="$(realpath "{{ file }}")"
    root="{{ justfile_directory() }}"
    case "$f" in
        "$root"/*.rs) scripts/format_hook.sh "$f" ;;
        "$root"/*.sh) shfmt -w -i 4 -ci "$f" ;;
        *) echo "no formatter owns $f: format *.rs or *.sh under $root" >&2; exit 1 ;;
    esac

fmt-shell:
    {{ shell_files }} | xargs -0 -r shfmt -w -i 4 -ci

check-shell:
    {{ shell_files }} | xargs -0 -r shellcheck
    {{ shell_files }} | xargs -0 -r shfmt -d -i 4 -ci

# The vendored upstream trees match their hash manifests (and upstream when its source is local).
check-vendor:
    python3 -I scripts/vendor.py check

# Upstream's files are upstream's, but for the patched ones, which say so.
check-copies:
    python3 -I scripts/copies.py check

# `core/` is free of warnings with each of its features alone and with all.
# `syn` is 3 and no other in the whole workspace (docs/QA.md, S14).
check-core:
    for features in "" fs io-util macros macros,rt net rt rt-multi-thread sync time; do \
        cargo clippy -q -p adaptif-gatotkaca-tokio-shim --features "$features" --message-format=short -- -D warnings; \
    done
    cargo clippy -q -p adaptif-gatotkaca-tokio-shim --all-features --all-targets --message-format=short -- -D warnings
    @syn="$(cargo tree --workspace --all-features --target all -e all --prefix none -f '{p}' | grep -E '^syn v' | cut -d' ' -f2 | sort -u)"; \
        [[ "$syn" == v3.* && "$syn" != *$'\n'* ]] || { echo "FAIL  syn is not 3 alone, but: ${syn:-none}"; exit 1; }

# `tokio-util/` compiles with each of its features alone, on the real tokio.
check-util:
    for features in "" codec compat io io-util join-map net rt time full; do \
        cargo clippy -q -p tokio-util --features "$features" --message-format=short -- -D warnings; \
    done
    cargo clippy -q -p tokio-util --features full --tests --message-format=short -- -D warnings

# `tokio-rustls/` compiles with each crypto provider, and with none.
check-rustls:
    for features in "" ring aws_lc_rs ring,early-data ring,tls12,logging,brotli,zlib; do \
        cargo clippy -q -p tokio-rustls --no-default-features --features "$features" --message-format=short -- -D warnings; \
    done

# Copy the pinned upstream source(s) into vendor/<crate>/ (all crates without an argument) and rewrite the manifests.
vendor-sync crate="":
    python3 -I scripts/vendor.py sync {{ crate }}

# The vendor script's own tests.
vendor-self-test:
    python3 -I scripts/vendor.py self-test

# The extractor's own tests: parses a fixture, emits the wrapper, compiles and runs it with rustc.
check-extract:
    python3 -I scripts/extract.py self-test

# Report what the extractor would take from source files or directories.
extract-report *paths:
    python3 -I scripts/extract.py report {{ paths }}

# The done gate: run before declaring work finished.
verify: check test
