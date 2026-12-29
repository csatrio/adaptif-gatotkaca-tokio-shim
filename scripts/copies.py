#!/usr/bin/env python3
"""The files here that are upstream's: those of tokio in `core/`, and all of `tokio-util/` and `tokio-rustls/`.

    python3 -I scripts/copies.py sync    # copy them again from vendor/; a patched file is left alone
    python3 -I scripts/copies.py check   # fail if a copy differs from upstream's, or a patched file has no `// shim:` marker

`vendor/` has the pinned releases (`just vendor-sync`).
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

IO = "async_buf_read async_read async_seek async_write join read_buf seek split"
IO_UTIL = """async_buf_read_ext async_read_ext async_seek_ext async_write_ext buf_reader buf_stream buf_writer chain copy
copy_bidirectional copy_buf empty fill_buf flush lines mem mod read read_buf read_exact read_int read_line read_to_end read_to_string
read_until repeat shutdown sink split take vec_with_initialized write write_all write_all_buf write_buf write_int write_vectored"""
FS = """canonicalize copy create_dir create_dir_all dir_builder file file_times hard_link metadata read read_link
read_to_string remove_dir remove_dir_all remove_file rename set_permissions symlink symlink_dir symlink_file symlink_metadata try_exists write"""
RWLOCK = "owned_read_guard owned_write_guard owned_write_guard_mapped read_guard write_guard write_guard_mapped"
FILES = [
    *(f"fs/{name}.rs" for name in FS.split()),
    "future/maybe_done.rs",
    "io/blocking.rs",
    *(f"macros/{name}.rs" for name in ("addr_of", "join", "select", "try_join")),
    "sync/broadcast.rs",
    "sync/mutex.rs",
    "sync/once_cell.rs",
    "sync/rwlock.rs",
    *(f"sync/rwlock/{name}.rs" for name in RWLOCK.split()),
    "task/task_local.rs",
    "util/as_ref.rs",
    "util/error.rs",
    "util/linked_list.rs",
    "util/typeid.rs",
    "util/wake_list.rs",
    *(f"io/{name}.rs" for name in IO.split()),
    *(f"io/util/{name}.rs" for name in IO_UTIL.split()),
    "time/error.rs",
    "time/instant.rs",
]
# Changed on purpose: generic over the runtime, without its context, or of another edition.
PATCHED = ["fs/open_options.rs", "fs/read_dir.rs", "macros/support.rs", "sync/watch.rs", "time/interval.rs", "time/timeout.rs"]


# Of the other two crates every file is upstream's. The patches of tokio-rustls make the TLS library a type parameter.
CRATES = {
    # Ours: upstream's: the copies, the patched files, and the files that are only ours.
    "core": ("tokio", FILES, PATCHED, None),
    "tokio-util": ("tokio-util", None, [], []),
    "tokio-rustls": ("tokio-rustls", None, ["client.rs", "common/handshake.rs", "common/mod.rs", "lib.rs", "server.rs"], ["source.rs"]),
}


def crates():
    """For each crate: our folder, upstream's, the names of the copies and of the patched files."""
    for ours, (theirs, copies, patched, own) in CRATES.items():
        ours, theirs = ROOT / ours / "src", ROOT / "vendor" / theirs / "src"
        if not theirs.is_dir():
            sys.exit(f"FAIL  no {theirs}: run `just vendor-sync`")
        if copies is None:
            copies = [name for path in sorted(theirs.rglob("*.rs")) if (name := str(path.relative_to(theirs))) not in patched]
        yield ours, theirs, copies, patched, own


def sync():
    for ours, theirs, copies, _, _ in crates():
        for name in copies:
            (ours / name).parent.mkdir(parents=True, exist_ok=True)
            (ours / name).write_bytes((theirs / name).read_bytes())


def check():
    bad = []
    for ours, theirs, copies, patched, own in crates():
        for name in copies:
            if not (ours / name).is_file() or (ours / name).read_bytes() != (theirs / name).read_bytes():
                bad.append(f"{ours / name}: differs from upstream's")
        for name in patched:
            text = (ours / name).read_bytes()
            if text == (theirs / name).read_bytes() or b"// shim:" not in text:
                bad.append(f"{ours / name}: listed as patched, but the same as upstream's or without a `// shim:` marker")
        if own is not None:
            known = {*copies, *patched, *own}
            bad += [f"{path}: neither upstream's nor listed" for path in ours.rglob("*.rs") if str(path.relative_to(ours)) not in known]
    for line in bad:
        print("FAIL ", line)
    sys.exit(bool(bad))


commands = {"sync": sync, "check": check}
if len(sys.argv) != 2 or sys.argv[1] not in commands:
    sys.exit(__doc__)
commands[sys.argv[1]]()
