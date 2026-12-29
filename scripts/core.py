#!/usr/bin/env python3
"""The files of `core/` that are tokio's.

    python3 -I scripts/core.py sync    # copy them again from vendor/tokio; a patched file is left alone
    python3 -I scripts/core.py check   # fail if a copy differs from tokio's, or a patched file has no `// shim:` marker

`vendor/tokio` is the pinned release (`just vendor-sync tokio`).
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OURS, THEIRS = ROOT / "core" / "src", ROOT / "vendor" / "tokio" / "src"

IO = "async_buf_read async_read async_seek async_write join read_buf seek split"
IO_UTIL = """async_buf_read_ext async_read_ext async_seek_ext async_write_ext buf_reader buf_stream buf_writer chain copy
copy_bidirectional copy_buf empty fill_buf flush lines mem mod read read_buf read_exact read_int read_line read_to_end read_to_string
read_until repeat shutdown sink split take vec_with_initialized write write_all write_all_buf write_buf write_int write_vectored"""
FILES = [
    "future/maybe_done.rs",
    *(f"macros/{name}.rs" for name in ("join", "select", "try_join")),
    "task/task_local.rs",
    *(f"io/{name}.rs" for name in IO.split()),
    *(f"io/util/{name}.rs" for name in IO_UTIL.split()),
    "time/error.rs",
    "time/instant.rs",
]
# Changed on purpose: generic over the runtime, or without its context.
PATCHED = ["macros/support.rs", "time/interval.rs", "time/timeout.rs"]


def sync():
    for name in FILES:
        (OURS / name).write_bytes((THEIRS / name).read_bytes())


def check():
    bad = [f"{name}: differs from tokio's" for name in FILES if (OURS / name).read_bytes() != (THEIRS / name).read_bytes()]
    for name in PATCHED:
        ours = (OURS / name).read_bytes()
        if ours == (THEIRS / name).read_bytes() or b"// shim:" not in ours:
            bad.append(f"{name}: listed as patched, but the same as tokio's or without a `// shim:` marker")
    for line in bad:
        print("FAIL ", line)
    sys.exit(bool(bad))


commands = {"sync": sync, "check": check}
if len(sys.argv) != 2 or sys.argv[1] not in commands:
    sys.exit(__doc__)
if not THEIRS.is_dir():
    sys.exit("FAIL  no vendor/tokio: run `just vendor-sync tokio`")
commands[sys.argv[1]]()
