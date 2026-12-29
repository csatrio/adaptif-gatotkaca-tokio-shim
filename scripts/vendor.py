#!/usr/bin/env python3
"""Vendor upstream crates into this repository, verbatim, with a hash manifest.

The upstream source is pinned by crate name and version. It is found, in order, from `--source <dir>`, from
`$VENDOR_SOURCE`, from cargo's registry source cache, from this repository's `target/vendor-cache/`, and only for
`sync` (unless `--offline`) from crates.io. `vendor/` is not tracked in git; `sync` creates the `vendor/` directory
and `vendor/<crate>/` when they are missing. Every vendored file is copied byte for byte and recorded in
`vendor/<crate>/MANIFEST.toml` with its sha256 and status (`verbatim` now; the manifest leaves room for `patched`,
`own` and `extracted` once the extraction pass writes files).

Commands, run from anywhere with `python3 -I scripts/vendor.py`:
  sync [crate] [--source DIR] [--offline] copy pinned upstream source(s) into vendor/<crate>/ and write the manifest
  check [crate] [--source DIR]            verify the vendored tree against its manifest and, when available, upstream
  status crate                            print the manifest summary
  self-test                               run the script's own tests in a temporary directory
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

REPO_ROOT = Path(__file__).resolve().parent.parent
MANIFEST_NAME = "MANIFEST.toml"
MANIFEST_FORMAT = 1
ALLOWED_STATUSES = ("verbatim", "patched", "own", "extracted")


@dataclass(frozen=True)
class Crate:
    name: str
    version: str
    features: tuple[str, ...]


CRATES = {
    "tokio": Crate("tokio", "1.55.1", ("io-util", "net", "rt-multi-thread", "time")),
    "tokio-util": Crate("tokio-util", "0.7.20", ("rt",)),
    "tokio-rustls": Crate("tokio-rustls", "0.26.6", ("ring",)),
}


class VendorError(Exception):
    pass


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def parse_manifest_package(path: Path) -> tuple[str, str]:
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    package = data.get("package", {})
    return package.get("name", ""), package.get("version", "")


def validate_source(path: Path, crate: Crate) -> Path:
    if not path.is_dir():
        raise VendorError(f"upstream source is not a directory: {path}")
    manifest = path / "Cargo.toml"
    if not manifest.is_file():
        raise VendorError(f"upstream source has no Cargo.toml: {path}")
    name, version = parse_manifest_package(manifest)
    if name != crate.name or version != crate.version:
        raise VendorError(f"upstream source is {name} {version}, wanted {crate.name} {crate.version}: {path}")
    if not (path / "src").is_dir():
        raise VendorError(f"upstream source has no src/ directory: {path}")
    return path


def find_local_source(crate: Crate, repo: Path, explicit: str | None) -> Path | None:
    if explicit:
        return validate_source(Path(explicit).expanduser().resolve(), crate)
    env = Path(repo) / "target" / "vendor-cache" / f"{crate.name}-{crate.version}"
    if env.is_dir():
        return validate_source(env, crate)
    registry = Path.home() / ".cargo" / "registry" / "src"
    if registry.is_dir():
        wanted = f"{crate.name}-{crate.version}"
        for root in sorted(registry.iterdir()):
            candidate = root / wanted
            if candidate.is_dir():
                return validate_source(candidate, crate)
    return None


def download_source(crate: Crate, repo: Path) -> Path:
    cache = repo / "target" / "vendor-cache"
    dest = cache / f"{crate.name}-{crate.version}"
    if dest.is_dir():
        return validate_source(dest, crate)
    cache.mkdir(parents=True, exist_ok=True)
    archive = cache / f"{crate.name}-{crate.version}.crate"
    url = f"https://crates.io/api/v1/crates/{crate.name}/{crate.version}/download"
    request = urllib.request.Request(url, headers={"User-Agent": "adaptif-gatotkaca-tokio-shim vendor.py"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response, archive.open("wb") as handle:
            shutil.copyfileobj(response, handle)
    except Exception as error:  # network or HTTP failure
        archive.unlink(missing_ok=True)
        raise VendorError(f"could not download {crate.name} {crate.version} from {url}: {error}") from error
    staging = Path(tempfile.mkdtemp(prefix=f".{crate.name}-{crate.version}-", dir=cache))
    prefix = f"{crate.name}-{crate.version}"
    try:
        with tarfile.open(archive, "r:gz") as tar:
            for member in tar.getmembers():
                parts = PurePosixPath(member.name).parts
                if not parts or parts[0] != prefix:
                    raise VendorError(f"unexpected archive member: {member.name}")
                if member.issym() or member.islnk() or member.isdev():
                    raise VendorError(f"unsupported archive member: {member.name}")
                if not (member.isfile() or member.isdir()):
                    raise VendorError(f"unsupported archive member: {member.name}")
            tar.extractall(staging, filter="data")
        extracted = staging / prefix
        validate_source(extracted, crate)
        extracted.rename(dest)
    finally:
        shutil.rmtree(staging, ignore_errors=True)
        archive.unlink(missing_ok=True)
    return dest


def locate_source(crate: Crate, repo: Path, explicit: str | None, allow_download: bool) -> Path:
    found = find_local_source(crate, repo, explicit)
    if found is not None:
        return found
    if allow_download:
        return download_source(crate, repo)
    raise VendorError(f"no local source for {crate.name} {crate.version}; pass --source or run sync without --offline")


def selected_files(source: Path) -> list[str]:
    files = []
    for path in (source / "src").rglob("*.rs"):
        if path.is_file():
            files.append(path.relative_to(source).as_posix())
    for name in ("Cargo.toml.orig", "LICENSE"):
        if (source / name).is_file():
            files.append(name)
    return sorted(files)


def manifest_path(repo: Path, crate: Crate) -> Path:
    return repo / "vendor" / crate.name / MANIFEST_NAME


def render_manifest(crate: Crate, files: dict[str, str]) -> str:
    lines = [
        "# Managed by scripts/vendor.py. Do not edit by hand.",
        f"format = {MANIFEST_FORMAT}",
        "",
        "[package]",
        f'name = "{crate.name}"',
        f'version = "{crate.version}"',
        'source = "crates.io"',
        "target_features = [" + ", ".join(f'"{feature}"' for feature in crate.features) + "]",
        "",
    ]
    for rel in sorted(files):
        lines.append(f'[files."{rel}"]')
        lines.append('status = "verbatim"')
        lines.append(f'sha256 = "{files[rel]}"')
        lines.append("")
    return "\n".join(lines)


def load_manifest(path: Path, crate: Crate) -> dict:
    if not path.is_file():
        raise VendorError(f"manifest is missing: {path} (run `python3 -I scripts/vendor.py sync {crate.name}`)")
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError as error:
        raise VendorError(f"cannot parse {path}: {error}") from error
    if data.get("format") != MANIFEST_FORMAT:
        raise VendorError(f"{path}: unsupported manifest format {data.get('format')!r}")
    package = data.get("package", {})
    if package.get("name") != crate.name or package.get("version") != crate.version:
        raise VendorError(f"{path}: manifest names {package.get('name')} {package.get('version')}, wanted {crate.name} {crate.version}")
    files = data.get("files", {})
    if not isinstance(files, dict):
        raise VendorError(f"{path}: [files] is not a table")
    for rel, entry in files.items():
        status = entry.get("status")
        if status not in ALLOWED_STATUSES:
            raise VendorError(f"{path}: {rel}: unknown status {status!r}")
        if not isinstance(entry.get("sha256"), str) or len(entry["sha256"]) != 64:
            raise VendorError(f"{path}: {rel}: sha256 is missing or malformed")
    return data


def sync(crate: Crate, repo: Path, explicit_source: str | None = None, allow_download: bool = True) -> tuple[int, int, int]:
    vendor_root = repo / "vendor"
    vendor_root.mkdir(parents=True, exist_ok=True)
    source = locate_source(crate, repo, explicit_source, allow_download)
    out = vendor_root / crate.name
    out.mkdir(parents=True, exist_ok=True)
    files = selected_files(source)
    hashes: dict[str, str] = {}
    written = 0
    for rel in files:
        data = (source / rel).read_bytes()
        hashes[rel] = sha256_bytes(data)
        dest = out / rel
        if dest.is_file() and dest.read_bytes() == data:
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        written += 1
    desired = set(files)
    removed = 0
    for path in sorted(out.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(out).as_posix()
        if rel == MANIFEST_NAME or rel in desired:
            continue
        path.unlink()
        removed += 1
    for path in sorted((p for p in out.rglob("*") if p.is_dir()), reverse=True):
        if not any(path.iterdir()):
            path.rmdir()
    manifest = out / MANIFEST_NAME
    manifest.write_text(render_manifest(crate, hashes), encoding="utf-8")
    return len(files), written, removed


def check(crate: Crate, repo: Path, explicit_source: str | None = None) -> list[str]:
    issues: list[str] = []
    out = repo / "vendor" / crate.name
    manifest_file = manifest_path(repo, crate)
    try:
        manifest = load_manifest(manifest_file, crate)
    except VendorError as error:
        return [str(error)]
    entries = manifest["files"]
    for rel, entry in sorted(entries.items()):
        path = out / rel
        if not path.is_file():
            issues.append(f"missing: vendor/{crate.name}/{rel}")
            continue
        actual = sha256_file(path)
        if actual != entry["sha256"]:
            issues.append(f"sha256 mismatch: vendor/{crate.name}/{rel} (manifest {entry['sha256'][:12]}, file {actual[:12]})")
    for path in sorted(out.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(out).as_posix()
        if rel != MANIFEST_NAME and rel not in entries:
            issues.append(f"unexpected file: vendor/{crate.name}/{rel}")
    source = find_local_source(crate, repo, explicit_source)
    if source is None:
        print(f"note  upstream source for {crate.name} {crate.version} not local; checked manifest hashes only")
        return issues
    for rel, entry in sorted(entries.items()):
        if entry["status"] != "verbatim":
            continue
        upstream = source / rel
        if not upstream.is_file():
            issues.append(f"upstream file missing: {crate.name} {crate.version} {rel}")
            continue
        if sha256_file(upstream) != entry["sha256"]:
            issues.append(f"upstream drift: {rel} differs from vendored copy")
    return issues


def cmd_sync(args: argparse.Namespace) -> int:
    names = [args.crate] if args.crate else list(CRATES)
    try:
        for name in names:
            crate = CRATES[name]
            total, written, removed = sync(crate, REPO_ROOT, args.source, not args.offline)
            print(f"synced {crate.name} {crate.version}: {total} files, {written} written, {removed} removed")
    except VendorError as error:
        print(f"error  {error}", file=sys.stderr)
        return 2
    return 0


def cmd_check(args: argparse.Namespace) -> int:
    names = [args.crate] if args.crate else sorted(CRATES)
    failed = False
    for name in names:
        issues = check(CRATES[name], REPO_ROOT, args.source)
        if issues:
            failed = True
            for issue in issues:
                print(f"todo  {issue}")
        else:
            print(f"ok: vendor/{name} matches its manifest")
    return 1 if failed else 0


def cmd_status(args: argparse.Namespace) -> int:
    crate = CRATES[args.crate]
    manifest = load_manifest(manifest_path(REPO_ROOT, crate), crate)
    counts: dict[str, int] = {}
    for entry in manifest["files"].values():
        counts[entry["status"]] = counts.get(entry["status"], 0) + 1
    summary = ", ".join(f"{count} {status}" for status, count in sorted(counts.items()))
    print(f"{crate.name} {crate.version} (features: {', '.join(crate.features)}): {len(manifest['files'])} files ({summary})")
    return 0


def run_self_test() -> int:
    crate = Crate("tokio", "1.55.1", ("io-util", "net", "rt-multi-thread", "time"))
    with tempfile.TemporaryDirectory(prefix="vendor-test-") as tmp:
        base = Path(tmp)
        upstream = base / "upstream"
        repo = base / "repo"
        (upstream / "src" / "a").mkdir(parents=True)
        (upstream / "Cargo.toml").write_text('[package]\nname = "tokio"\nversion = "1.55.1"\n', encoding="utf-8")
        (upstream / "Cargo.toml.orig").write_text("name = tokio\n", encoding="utf-8")
        (upstream / "LICENSE").write_text("MIT\n", encoding="utf-8")
        (upstream / "src" / "lib.rs").write_text("pub mod a;\n", encoding="utf-8")
        (upstream / "src" / "a" / "mod.rs").write_text("pub struct A;\n", encoding="utf-8")
        assert not (repo / "vendor").exists()

        total, written, removed = sync(crate, repo, str(upstream), allow_download=False)
        assert (repo / "vendor").is_dir()
        assert (total, written, removed) == (4, 4, 0), (total, written, removed)
        assert (repo / "vendor" / "tokio" / "src" / "a" / "mod.rs").is_file()
        assert not check(crate, repo, str(upstream)), check(crate, repo, str(upstream))

        vendored = repo / "vendor" / "tokio" / "src" / "lib.rs"
        vendored.write_text("tampered\n", encoding="utf-8")
        issues = check(crate, repo, str(upstream))
        assert any("sha256 mismatch" in issue for issue in issues), issues

        (repo / "vendor" / "tokio" / "src" / "extra.rs").write_text("", encoding="utf-8")
        issues = check(crate, repo, str(upstream))
        assert any("unexpected file" in issue for issue in issues), issues
        _, _, removed = sync(crate, repo, str(upstream), allow_download=False)
        assert removed == 1, removed
        assert not (repo / "vendor" / "tokio" / "src" / "extra.rs").exists()

        (upstream / "src" / "lib.rs").write_text("pub mod changed;\n", encoding="utf-8")
        issues = check(crate, repo, str(upstream))
        assert any("upstream drift" in issue for issue in issues), issues

        total, written, removed = sync(crate, repo, str(upstream), allow_download=False)
        assert (written, removed) == (1, 0), (written, removed)
        total, written, removed = sync(crate, repo, str(upstream), allow_download=False)
        assert (written, removed) == (0, 0), (written, removed)
        assert not check(crate, repo, str(upstream)), check(crate, repo, str(upstream))

    print("self-test: ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Vendor pinned upstream crates with a hash manifest.")
    sub = parser.add_subparsers(dest="command", required=True)

    sync_parser = sub.add_parser("sync", help="copy the pinned upstream source into vendor/<crate>/")
    sync_parser.add_argument("crate", nargs="?", choices=sorted(CRATES))
    sync_parser.add_argument("--source", help="path to an extracted upstream crate directory")
    sync_parser.add_argument("--offline", action="store_true", help="never download from crates.io")
    sync_parser.set_defaults(func=cmd_sync)

    check_parser = sub.add_parser("check", help="verify vendored files against the manifest and upstream")
    check_parser.add_argument("crate", nargs="?", choices=sorted(CRATES))
    check_parser.add_argument("--source", help="path to an extracted upstream crate directory")
    check_parser.set_defaults(func=cmd_check)

    status_parser = sub.add_parser("status", help="print the manifest summary")
    status_parser.add_argument("crate", choices=sorted(CRATES))
    status_parser.set_defaults(func=cmd_status)

    self_parser = sub.add_parser("self-test", help="run the script's own tests")
    self_parser.set_defaults(func=lambda _args: run_self_test())

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
