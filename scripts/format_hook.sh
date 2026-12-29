#!/usr/bin/env bash
# Format one Rust file with the Rust formatter and the repository's rustfmt configuration. It is called through
# `just format-file <file>`, which routes any .rs file under this folder here. A file that is not Rust is refused.
#   scripts/format_hook.sh <file.rs>
set -euo pipefail
# macOS guard: begin (light)
# Gated by OS. Before macOS 13 there is no realpath: stand in for it. Nothing happens elsewhere.
if [[ "${GUARD_OS:-$(uname -s)}" == Darwin ]] && ! command -v realpath >/dev/null; then
    realpath() { (cd "$(dirname "$1")" && printf '%s/%s\n' "$(pwd -P)" "$(basename "$1")"); }
fi
# macOS guard: end
[[ $# -eq 1 ]] || {
    echo "usage: $0 <file.rs>" >&2
    exit 2
}
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
f="$(realpath "$1")"
case "$f" in
    "$here"/vendor/*)
        echo "vendored file, not formatted: $1" >&2
        exit 1
        ;;
    "$here"/*.rs) ;;
    *)
        echo "not a .rs file under this folder: $1" >&2
        exit 1
        ;;
esac
# `core/` has another edition than the other two crates.
edition=2021
[[ "$f" != "$here"/core/* ]] || edition=2024
rustfmt --edition "$edition" --config-path "$here/rustfmt.toml" "$f"
