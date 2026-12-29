#!/usr/bin/env python3
"""Extract implementor traits and delegating wrappers from vendored Rust source.

The pattern is `tokio/src/examples/extraction.rs`: for each braced, non-generic struct with inherent methods
taking a `self` receiver, emit

    trait <Name>Impl: Send + Sync { <signatures, receiver normalised to &self> }
    struct <Name> { implementation: &'static dyn <Name>Impl }
    impl <Name> { fn construct(...) -> Self; ...delegating inherent methods... }

Wrapper methods keep the upstream visibility and signature (including `&mut self` and `self` by value) and carry
`#[inline]`. Trait methods always take `&self`, so a shared `&'static dyn` reference can call them. `Self` in a
trait signature means the implementor's type, so it is rewritten to the wrapper struct's name there. Struct fields
are dropped, which removes upstream internal dependencies; a method whose signature names a forbidden dependency is
reported as unsupported and not emitted. The generated file is checked for forbidden dependency identifiers before it
is returned.

Commands, run from anywhere with `python3 -I scripts/extract.py`:
  report PATH... [--struct NAME]          scan files or directories and print what would be extracted and why not
  emit FILE [--struct NAME] [--out PATH]  print or write the generated module for one source file
  generate [--crate NAME] [--report]      generate the shim crate source trees from the vendored sources
  check-generated [--crate NAME]          verify the generated crate source trees are up to date
  overrideable PATH... [--readme FILE]    list or record the generated files with generic items
  self-test                               run the script's own tests in a temporary directory
"""

from __future__ import annotations

import argparse
import dataclasses
import hashlib
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

FORBIDDEN_DEPS = (
    "tokio",
    "tokio_rustls",
    "tokio_util",
    "mio",
    "socket2",
    "libc",
    "rustls",
    "rustls_pki_types",
    "ring",
    "aws_lc_rs",
    "pin_project_lite",
    "tracing",
    "bytes",
    "futures_core",
    "futures_io",
    "futures_sink",
    "futures_util",
    "slab",
    "hashbrown",
    "tower_service",
)
TRANSPARENT_MACROS = {"pin_project"}
SAFE_ATTRIBUTE_ROOTS = {"allow", "cfg", "cfg_attr", "deprecated", "must_use", "track_caller", "doc"}
OPEN_TO_CLOSE = {"(": ")", "[": "]", "{": "}"}


class ExtractError(Exception):
    pass


@dataclasses.dataclass
class Token:
    kind: str  # ident, punct, literal, lifetime, comment
    text: str
    start: int
    end: int


@dataclasses.dataclass
class StructInfo:
    name: str
    vis: str
    docs: list[str]
    attrs: list[str]
    has_generics: bool
    has_where: bool
    body_kind: str
    label: str


@dataclasses.dataclass
class Param:
    text: str
    name: str | None
    pattern_error: str | None


@dataclasses.dataclass
class Method:
    name: str
    vis: str
    docs: list[str]
    attrs: list[str]
    receiver: str | None  # shared, mut, owned, typed or None
    receiver_text: str | None
    params: list[Param]
    ret: str | None
    has_generics: bool
    has_where: bool
    modifiers: list[str]
    attrs_error: str | None
    sig_tokens: list[Token]
    src: str
    forbidden: tuple[str, ...] = FORBIDDEN_DEPS


@dataclasses.dataclass
class ImplBlock:
    target: str
    methods: list[Method]
    supported_header: bool
    header_note: str | None


@dataclasses.dataclass
class Extraction:
    source_label: str
    structs: list[StructInfo]
    impls: list[ImplBlock]
    uses: list[str]
    struct_issues: list[tuple[str, str]]
    impl_issues: list[tuple[str, str]]
    stripped: int  # braced structs seen
    generic_items: list[tuple[str, str]] = dataclasses.field(default_factory=list)
    pub_uses: list[str] = dataclasses.field(default_factory=list)


# ---------------------------------------------------------------- lexer


def _is_ident_start(ch: str) -> bool:
    return ch.isalpha() or ch == "_"


def _is_ident_continue(ch: str) -> bool:
    return ch.isalnum() or ch == "_"


def _consume_quoted(src: str, i: int, quote: str) -> int:
    j = i + 1
    while j < len(src):
        if src[j] == "\\":
            j += 2
            continue
        if src[j] == quote:
            return j + 1
        j += 1
    raise ExtractError("unterminated string literal")


def _consume_raw_string(src: str, i: int, prefix_len: int) -> int:
    j = i + prefix_len
    hashes = 0
    while j < len(src) and src[j] == "#":
        hashes += 1
        j += 1
    if j >= len(src) or src[j] != '"':
        return -1
    j += 1
    closing = '"' + "#" * hashes
    end = src.find(closing, j)
    if end < 0:
        raise ExtractError("unterminated raw string literal")
    return end + len(closing)


def lex(src: str) -> list[Token]:
    tokens: list[Token] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        if ch.isspace():
            i += 1
            continue
        if src.startswith("//", i):
            end = src.find("\n", i)
            if end < 0:
                end = n
            tokens.append(Token("comment", src[i:end], i, end))
            i = end
            continue
        if src.startswith("/*", i):
            depth = 1
            j = i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            if depth:
                raise ExtractError("unterminated block comment")
            tokens.append(Token("comment", src[i:j], i, j))
            i = j
            continue
        # Raw strings: r"...", r#"..."#, br"...", cr"..."
        raw_prefix = None
        for prefix in ("br", "cr", "r"):
            if src.startswith(prefix, i):
                cand = _consume_raw_string(src, i, len(prefix))
                if cand >= 0:
                    raw_prefix = cand
                    break
        if raw_prefix is not None:
            tokens.append(Token("literal", src[i:raw_prefix], i, raw_prefix))
            i = raw_prefix
            continue
        # Byte/C strings and plain strings.
        if ch == '"' or (ch in "bc" and i + 1 < n and src[i + 1] == '"') or (ch == "b" and i + 1 < n and src[i + 1] == "'"):
            if ch == "b" and i + 1 < n and src[i + 1] == "'":
                end = _consume_quoted(src, i + 1, "'")
                tokens.append(Token("literal", src[i:end], i, end))
                i = end
                continue
            q = i + 1 if ch in "bc" else i
            end = _consume_quoted(src, q, '"')
            tokens.append(Token("literal", src[i:end], i, end))
            i = end
            continue
        if ch == "'":
            # Lifetime or char literal.
            if i + 1 < n and src[i + 1] == "\\":
                end = _consume_quoted(src, i, "'")
                tokens.append(Token("literal", src[i:end], i, end))
                i = end
                continue
            if i + 2 < n and src[i + 2] == "'":
                tokens.append(Token("literal", src[i:i + 3], i, i + 3))
                i += 3
                continue
            j = i + 1
            if j < n and _is_ident_start(src[j]):
                j += 1
                while j < n and _is_ident_continue(src[j]):
                    j += 1
                tokens.append(Token("lifetime", src[i:j], i, j))
                i = j
                continue
            tokens.append(Token("punct", ch, i, i + 1))
            i += 1
            continue
        if _is_ident_start(ch):
            j = i + 1
            while j < n and _is_ident_continue(src[j]):
                j += 1
            tokens.append(Token("ident", src[i:j], i, j))
            i = j
            continue
        if ch.isdigit():
            j = i + 1
            while j < n and (src[j].isalnum() or src[j] in "._"):
                j += 1
            tokens.append(Token("literal", src[i:j], i, j))
            i = j
            continue
        tokens.append(Token("punct", ch, i, i + 1))
        i += 1
    return tokens


# ---------------------------------------------------------------- token helpers


def skip_comments(tokens: list[Token], i: int, hi: int | None = None) -> int:
    if hi is None:
        hi = len(tokens)
    while i < hi and tokens[i].kind == "comment":
        i += 1
    return i


def at(tokens: list[Token], i: int, hi: int | None = None) -> Token | None:
    if hi is None:
        hi = len(tokens)
    i = skip_comments(tokens, i, hi)
    if i >= hi:
        return None
    return tokens[i]


def index_at(tokens: list[Token], i: int, hi: int | None = None) -> int:
    if hi is None:
        hi = len(tokens)
    return skip_comments(tokens, i, hi)


def skip_group(tokens: list[Token], i: int, hi: int | None = None) -> int:
    """`tokens[i]` is an opening delimiter; return the index after its matching closing delimiter."""
    if hi is None:
        hi = len(tokens)
    open_ch = tokens[i].text
    if open_ch not in OPEN_TO_CLOSE:
        raise ExtractError(f"not an opening delimiter: {open_ch!r}")
    close_ch = OPEN_TO_CLOSE[open_ch]
    depth = 1
    j = i + 1
    while j < hi:
        text = tokens[j].text
        if tokens[j].kind == "punct":
            if text == open_ch:
                depth += 1
            elif text == close_ch:
                depth -= 1
                if depth == 0:
                    return j + 1
        j += 1
    raise ExtractError(f"unclosed {open_ch!r}")


def skip_angles(tokens: list[Token], i: int, hi: int) -> int:
    if i >= hi or tokens[i].text != "<":
        raise ExtractError("not an angle bracket")
    depth = 0
    j = i
    while j < hi:
        tok = tokens[j]
        text = tok.text
        if text in OPEN_TO_CLOSE:
            j = skip_group(tokens, j, hi)
            continue
        if tok.kind == "punct":
            if text == "<":
                depth += 1
            elif text == ">":
                # The `>` of `->` is not a closing angle bracket.
                if not (j > i and tokens[j - 1].text == "-" and tokens[j - 1].end == tok.start):
                    depth -= 1
                    if depth == 0:
                        return j + 1
        j += 1
    raise ExtractError("unclosed angle bracket")


def slice_text(src: str, tokens: list[Token], lo: int, hi: int) -> str:
    if lo >= hi:
        return ""
    return src[tokens[lo].start:tokens[hi - 1].end].strip()


def replace_self(src: str, tokens: list[Token], lo: int, hi: int, replacement: str) -> str:
    if lo >= hi:
        return ""
    parts: list[str] = []
    pos = tokens[lo].start
    for tok in tokens[lo:hi]:
        parts.append(src[pos:tok.start])
        if tok.kind == "ident" and tok.text == "Self":
            parts.append(replacement)
        else:
            parts.append(tok.text)
        pos = tok.end
    parts.append(src[pos:tokens[hi - 1].end])
    return "".join(parts).strip()


def code_tokens(tokens: list[Token], lo: int, hi: int) -> list[Token]:
    return [tok for tok in tokens[lo:hi] if tok.kind != "comment"]


def has_ident(tokens: list[Token], lo: int, hi: int, word: str) -> bool:
    return any(tok.kind == "ident" and tok.text == word for tok in tokens[lo:hi] if tok.kind != "comment")


def forbidden_in_tokens(tokens: list[Token], lo: int, hi: int, extra: tuple[str, ...] = ()) -> str | None:
    names = set(FORBIDDEN_DEPS) | set(extra)
    for tok in tokens[lo:hi]:
        if tok.kind == "ident" and tok.text in names:
            return tok.text
    return None


def split_top_level(tokens: list[Token], lo: int, hi: int, sep: str = ",") -> list[tuple[int, int]]:
    """Split [lo, hi) at top-level `sep`, respecting (), [], {}, and <>."""
    parts: list[tuple[int, int]] = []
    start = lo
    i = lo
    while i < hi:
        tok = tokens[i]
        if tok.kind == "comment":
            i += 1
            continue
        text = tok.text
        if text in OPEN_TO_CLOSE:
            i = skip_group(tokens, i, hi)
            continue
        if text == "<":
            # Only treat `<` as generic nesting when it looks like one: followed by an identifier,
            # lifetime, `&`, `'`, `_`, `>` or another `<`.
            nxt = at(tokens, i + 1, hi)
            if nxt is not None and (nxt.kind in ("ident", "lifetime") or nxt.text in ("&", ">", "<", "_")):
                i = skip_angles(tokens, i, hi)
                continue
        if text == sep:
            parts.append((start, i))
            start = i + 1
        i += 1
    parts.append((start, hi))
    return parts


# ---------------------------------------------------------------- parsing


class Parser:
    def __init__(self, src: str, label: str):
        self.src = src
        self.label = label
        self.tokens = lex(src)
        self.structs: list[StructInfo] = []
        self.impls: list[ImplBlock] = []
        self.uses: list[str] = []
        self.struct_issues: list[tuple[str, str]] = []
        self.impl_issues: list[tuple[str, str]] = []
        self.generic_items: list[tuple[str, str]] = []
        self.pub_uses: list[str] = []
        self.forbidden: set[str] = set()
        self.collect_forbidden_aliases()

    def collect_forbidden_aliases(self) -> None:
        """Record local names bound by imports from a forbidden crate (including `as` aliases)."""
        i = 0
        hi = len(self.tokens)
        while i < hi:
            tok = self.tokens[i]
            if tok.kind == "ident" and tok.text == "use":
                j = i + 1
                depth = 0
                while j < hi:
                    t = self.tokens[j]
                    if t.kind == "comment":
                        j += 1
                        continue
                    if t.text in OPEN_TO_CLOSE:
                        depth += 1
                    elif t.text in OPEN_TO_CLOSE.values():
                        depth -= 1
                    elif t.text == ";" and depth == 0:
                        break
                    j += 1
                use_toks = [t for t in self.tokens[i + 1:j] if t.kind != "comment"]
                if any(t.kind == "ident" and t.text in FORBIDDEN_DEPS for t in use_toks):
                    self.forbidden.update(self.bound_names(use_toks))
                i = j + 1
                continue
            i += 1
        if self.forbidden:
            self.forbidden = {name for name in self.forbidden if name not in ("crate", "self", "super", "*")}
        else:
            self.forbidden = set()

    @staticmethod
    def bound_names(use_toks: list[Token]) -> set[str]:
        names: set[str] = set()
        # Split on commas outside braces, then look inside a brace group too.
        depth = 0
        start = 0
        items: list[list[Token]] = []
        for idx, tok in enumerate(use_toks):
            if tok.text == "{":
                depth += 1
            elif tok.text == "}":
                depth -= 1
            elif tok.text == "," and depth == 0:
                items.append(use_toks[start:idx])
                start = idx + 1
        items.append(use_toks[start:])
        for item in items:
            item = [t for t in item if t.text not in ("pub",)]
            if not item:
                continue
            brace = next((idx for idx, t in enumerate(item) if t.text == "{"), None)
            if brace is not None:
                close = len(item) - 1
                while close > brace and item[close].text != "}":
                    close -= 1
                inner = item[brace + 1:close]
                for sub in Parser.split_use_items(inner):
                    names.update(Parser.bound_names(sub))
                continue
            as_idx = next((idx for idx, t in enumerate(item) if t.text == "as"), None)
            if as_idx is not None and as_idx + 1 < len(item) and item[as_idx + 1].kind == "ident":
                names.add(item[as_idx + 1].text)
                continue
            idents = [t.text for t in item if t.kind == "ident" and t.text not in ("crate", "self", "super")]
            if idents:
                names.add(idents[-1])
        return names

    @staticmethod
    def split_use_items(toks: list[Token]) -> list[list[Token]]:
        items: list[list[Token]] = []
        depth = 0
        start = 0
        for idx, tok in enumerate(toks):
            if tok.text == "{":
                depth += 1
            elif tok.text == "}":
                depth -= 1
            elif tok.text == "," and depth == 0:
                items.append(toks[start:idx])
                start = idx + 1
        items.append(toks[start:])
        return [item for item in items if item]

    # ---- prefix helpers

    def parse_prefix(self, i: int, hi: int) -> tuple[list[str], list[str], str, int]:
        docs: list[str] = []
        attrs: list[str] = []
        while i < hi:
            tok = self.tokens[i]
            if tok.kind == "comment":
                if self.is_doc_comment(tok.text):
                    docs.append(tok.text.strip())
                i += 1
                continue
            if tok.text == "#" and i + 1 < hi:
                k = index_at(self.tokens, i + 1, hi)
                if k < hi and self.tokens[k].text == "!":
                    k = index_at(self.tokens, k + 1, hi)
                if k < hi and self.tokens[k].text == "[":
                    end = skip_group(self.tokens, k, hi)
                    attrs.append(self.src[tok.start:self.tokens[end - 1].end])
                    i = end
                    continue
            break
        vis = ""
        tok = at(self.tokens, i, hi)
        if tok is not None and tok.kind == "ident" and tok.text == "pub":
            vis_start = tok.start
            k = index_at(self.tokens, i + 1, hi)
            if k < hi and self.tokens[k].text == "(":
                end = skip_group(self.tokens, k, hi)
                vis = self.src[vis_start:self.tokens[end - 1].end].strip()
                i = end
            else:
                vis = "pub"
                i = k
        return docs, attrs, vis, i

    @staticmethod
    def is_doc_comment(text: str) -> bool:
        if text.startswith("///") and not text.startswith("////"):
            return True
        if text.startswith("/**") and not text.startswith("/***"):
            return True
        return False

    def skip_use(self, i: int, hi: int) -> int:
        j = i
        while j < hi:
            tok = self.tokens[j]
            if tok.kind == "comment":
                j += 1
                continue
            if tok.text in OPEN_TO_CLOSE:
                j = skip_group(self.tokens, j, hi)
                continue
            if tok.text == ";":
                return j + 1
            j += 1
        return hi

    def skip_item(self, i: int, hi: int) -> int:
        j = i
        while j < hi:
            tok = self.tokens[j]
            text = tok.text
            if tok.kind == "punct":
                if text == ";":
                    return j + 1
                if text in ("(", "[", "{"):
                    j = skip_group(self.tokens, j, hi)
                    if text == "{":
                        # An item with a braced body ends at `}`; a trailing `;` is not part of it.
                        return j
                    continue
            j += 1
        return hi

    def macro_dispatch(self, i: int, hi: int) -> tuple[str | None, int]:
        """If tokens[i] starts a macro invocation, return (name, index after it), else (None, i)."""
        j = i
        if j >= hi or self.tokens[j].kind != "ident":
            return None, i
        last = self.tokens[j].text
        j += 1
        while True:
            k = index_at(self.tokens, j, hi)
            if k + 1 < hi and self.tokens[k].text == ":" and self.tokens[k + 1].text == ":":
                k2 = index_at(self.tokens, k + 2, hi)
                if k2 < hi and self.tokens[k2].kind == "ident":
                    last = self.tokens[k2].text
                    j = k2 + 1
                    continue
            break
        k = index_at(self.tokens, j, hi)
        if k >= hi or self.tokens[k].text != "!":
            return None, i
        k = index_at(self.tokens, k + 1, hi)
        if k >= hi:
            return last, k
        if self.tokens[k].text in OPEN_TO_CLOSE:
            end = skip_group(self.tokens, k, hi)
            if end < hi and self.tokens[end].text == ";":
                end += 1
            return last, end
        if self.tokens[k].kind == "ident":
            # A `macro! ident` form; leave it to the item skipper.
            return last, k
        return last, k

    # ---- scope scanning (items)

    def parse_scope(self, lo: int, hi: int) -> None:
        i = lo
        while i < hi:
            i = skip_comments(self.tokens, i, hi)
            if i >= hi:
                break
            tok = self.tokens[i]
            # A transparent macro wraps items: cfg_*! { ... }, pin_project! { ... }.
            if tok.kind == "ident":
                name, end = self.macro_dispatch(i, hi)
                if name is not None:
                    if name.startswith("cfg_") or name in TRANSPARENT_MACROS:
                        # Find the opening delimiter of the macro body.
                        j = i
                        while j < hi and not (self.tokens[j].kind == "punct" and self.tokens[j].text in OPEN_TO_CLOSE):
                            j += 1
                        if j < hi:
                            body_end = skip_group(self.tokens, j, hi)
                            self.parse_scope(j + 1, body_end - 1)
                            i = body_end
                            if i < hi and self.tokens[i].text == ";":
                                i += 1
                            continue
                    # Any other macro invocation: skip it whole.
                    i = end
                    continue

            docs, attrs, vis, i2 = self.parse_prefix(i, hi)
            if i2 >= hi:
                break
            tok = self.tokens[i2]
            if tok.kind == "ident":
                mname, _ = self.macro_dispatch(i2, hi)
                if mname is not None and (mname.startswith("cfg_") or mname in TRANSPARENT_MACROS):
                    j = i2
                    while j < hi and not (self.tokens[j].kind == "punct" and self.tokens[j].text in OPEN_TO_CLOSE):
                        j += 1
                    if j < hi:
                        body_end = skip_group(self.tokens, j, hi)
                        self.parse_scope(j + 1, body_end - 1)
                        i = body_end
                        if i < hi and self.tokens[i].text == ";":
                            i += 1
                        continue
            if tok.kind == "ident" and tok.text == "struct":
                i = self.parse_struct(i2, vis, docs, attrs, hi)
                continue
            if tok.kind == "ident" and tok.text == "impl":
                i = self.parse_impl(i2, hi)
                continue
            if tok.kind == "ident" and tok.text == "use":
                end = self.skip_use(i2, hi)
                raw = self.src[tok.start:self.tokens[end - 1].end].strip()
                if forbidden_in_tokens(self.tokens, i2, end, tuple(self.forbidden)) is None:
                    if raw.startswith("use ") and raw.endswith(";"):
                        if vis.startswith("pub"):
                            self.pub_uses.append(vis + " " + raw)
                        else:
                            self.uses.append(raw)
                i = end
                continue
            if tok.kind == "ident" and tok.text == "macro_rules":
                _, end = self.macro_dispatch(i2, hi)
                i = end if end > i2 else self.skip_item(i2, hi)
                continue
            i = self.skip_item(i2, hi)

    # ---- structs

    def parse_struct(self, i: int, vis: str, docs: list[str], attrs: list[str], hi: int) -> int:
        # tokens[i] == 'struct'
        j = index_at(self.tokens, i + 1, hi)
        if j >= hi or self.tokens[j].kind != "ident":
            return self.skip_item(i, hi)
        name = self.tokens[j].text
        j = index_at(self.tokens, j + 1, hi)
        has_generics = False
        if j < hi and self.tokens[j].text == "<":
            has_generics = True
            j = skip_angles(self.tokens, j, hi)
        has_where = False
        body_kind = "unknown"
        while j < hi:
            tok = self.tokens[j]
            if tok.kind == "comment":
                j += 1
                continue
            if tok.text == "where":
                has_where = True
                j += 1
                continue
            if tok.text == "{":
                body_kind = "brace"
                end = skip_group(self.tokens, j, hi)
                break
            if tok.text == "(":
                body_kind = "tuple"
                end = skip_group(self.tokens, j, hi)
                k = index_at(self.tokens, end, hi)
                if k < hi and self.tokens[k].text == ";":
                    end = k + 1
                break
            if tok.text == ";":
                body_kind = "unit"
                end = j + 1
                break
            j += 1
        else:
            end = hi
        self.structs.append(StructInfo(name, vis, docs, attrs, has_generics, has_where, body_kind, self.label))
        if has_generics or has_where:
            self.generic_items.append(("struct", name))
        return end

    # ---- impls

    def parse_impl(self, i: int, hi: int) -> int:
        # tokens[i] == 'impl'
        j = i + 1
        header: list[Token] = []
        brace = None
        while j < hi:
            tok = self.tokens[j]
            if tok.kind == "comment":
                j += 1
                continue
            if tok.text == ";":
                return j + 1
            if tok.text == "{":
                brace = j
                break
            header.append(tok)
            j += 1
        if brace is None:
            return hi
        end = skip_group(self.tokens, brace, hi)

        header_texts = [tok.text for tok in header]
        has_for = any(tok.kind == "ident" and tok.text == "for" for tok in header)
        has_where = any(tok.kind == "ident" and tok.text == "where" for tok in header)
        starts_generics = bool(header and header[0].text == "<")
        simple_target = (
            len(header) == 1
            and header[0].kind == "ident"
            and header[0].text not in ("for", "unsafe", "const", "default")
        )
        target = header[0].text if simple_target else None
        if target is not None and not has_for and not has_where and not starts_generics:
            methods: list[Method] = []
            self.parse_impl_body(brace + 1, end - 1, methods)
            self.impls.append(ImplBlock(target, methods, True, None))
        else:
            reason = "trait impl" if has_for else "generic or qualified impl"
            if starts_generics or has_where:
                iname = target or next((tok.text for tok in header if tok.kind == "ident" and tok.text not in ("unsafe", "const", "for")), "<impl>")
                self.generic_items.append(("impl", iname))
            name = target or next((tok.text for tok in header if tok.kind == "ident" and tok.text not in ("unsafe", "const")), "<impl>")
            self.impls.append(ImplBlock(name, [], False, reason))
            # Check for a target name after `for` to report it usefully.
            if has_for and "for" in header_texts:
                idx = next(k for k, tok in enumerate(header) if tok.text == "for")
                if idx + 1 < len(header) and header[idx + 1].kind == "ident":
                    self.impls[-1] = ImplBlock(header[idx + 1].text, [], False, reason)
        return end

    def parse_impl_body(self, lo: int, hi: int, methods: list[Method]) -> None:
        i = lo
        while i < hi:
            i = skip_comments(self.tokens, i, hi)
            if i >= hi:
                break
            tok = self.tokens[i]
            if tok.kind == "ident":
                name, end = self.macro_dispatch(i, hi)
                if name is not None:
                    if name.startswith("cfg_"):
                        j = i
                        while j < hi and not (self.tokens[j].kind == "punct" and self.tokens[j].text in OPEN_TO_CLOSE):
                            j += 1
                        if j < hi:
                            body_end = skip_group(self.tokens, j, hi)
                            self.parse_impl_body(j + 1, body_end - 1, methods)
                            i = body_end
                            continue
                    i = end
                    continue
            docs, attrs, vis, i2 = self.parse_prefix(i, hi)
            if i2 >= hi:
                break
            modifiers: list[str] = []
            j = index_at(self.tokens, i2, hi)
            while j < hi:
                tok = self.tokens[j]
                if tok.kind == "ident" and tok.text in ("async", "unsafe", "const", "default"):
                    modifiers.append(tok.text)
                    j = index_at(self.tokens, j + 1, hi)
                    continue
                if tok.kind == "ident" and tok.text == "extern":
                    modifiers.append("extern")
                    j = index_at(self.tokens, j + 1, hi)
                    if j < hi and self.tokens[j].kind == "literal":
                        j = index_at(self.tokens, j + 1, hi)
                    continue
                break
            if j >= hi:
                break
            tok = self.tokens[j]
            if tok.kind != "ident" or tok.text != "fn":
                i = self.skip_item(j, hi)
                continue
            method, end = self.parse_method(j, vis, docs, attrs, modifiers, hi)
            if method is not None:
                methods.append(method)
            i = end

    def parse_method(self, fn_i: int, vis: str, docs: list[str], attrs: list[str], modifiers: list[str], hi: int) -> tuple[Method | None, int]:
        j = index_at(self.tokens, fn_i + 1, hi)
        if j >= hi or self.tokens[j].kind != "ident":
            return None, self.skip_item(fn_i, hi)
        name = self.tokens[j].text
        j = index_at(self.tokens, j + 1, hi)
        has_generics = False
        if j < hi and self.tokens[j].text == "<":
            has_generics = True
            j = skip_angles(self.tokens, j, hi)
        j = index_at(self.tokens, j, hi)
        if j >= hi or self.tokens[j].text != "(":
            return None, self.skip_item(fn_i, hi)
        params_open = j
        params_end = skip_group(self.tokens, params_open, hi)
        params_lo = params_open + 1
        params_hi = params_end - 1

        k = index_at(self.tokens, params_end, hi)
        ret_tokens: list[Token] = []
        ret_start = None
        if k + 1 < hi and self.tokens[k].text == "-" and self.tokens[k + 1].text == ">":
            k = index_at(self.tokens, k + 2, hi)
            ret_start = k
            while k < hi:
                tok = self.tokens[k]
                if tok.kind == "comment":
                    k += 1
                    continue
                if tok.text == "where" or tok.text == "{" or tok.text == ";":
                    break
                if tok.text in OPEN_TO_CLOSE:
                    k = skip_group(self.tokens, k, hi)
                    continue
                k += 1
            if ret_start is not None and k > ret_start:
                ret_tokens = [t for t in self.tokens[ret_start:k] if t.kind != "comment"]
        has_where = False
        k = index_at(self.tokens, k, hi)
        if k < hi and self.tokens[k].text == "where":
            has_where = True
            while k < hi:
                tok = self.tokens[k]
                if tok.kind == "comment":
                    k += 1
                    continue
                if tok.text == "{" or tok.text == ";":
                    break
                if tok.text in OPEN_TO_CLOSE:
                    k = skip_group(self.tokens, k, hi)
                    continue
                k += 1
        k = index_at(self.tokens, k, hi)
        if k < hi and self.tokens[k].text == "{":
            end = skip_group(self.tokens, k, hi)
        elif k < hi and self.tokens[k].text == ";":
            end = k + 1
        else:
            end = self.skip_item(k, hi)

        # Parse parameters.
        receiver: str | None = None
        receiver_text: str | None = None
        params: list[Param] = []
        segments = split_top_level(self.tokens, params_lo, params_hi)
        first = True
        for (p_lo, p_hi) in segments:
            raw_toks = code_tokens(self.tokens, p_lo, p_hi)
            if not raw_toks:
                continue
            raw = slice_text(self.src, self.tokens, p_lo, p_hi)
            if first:
                first = False
                recv = self.classify_receiver(raw_toks, raw)
                if recv is not None:
                    receiver, receiver_text = recv
                    continue
                else:
                    receiver = None
            # Normal parameter: pattern : type
            colon = None
            depth_guard = 0
            for idx, tok in enumerate(raw_toks):
                if tok.text in OPEN_TO_CLOSE:
                    # raw_toks already flattened tokens; skip matching using original positions is not available,
                    # but patterns/types with nested `:` are only inside paths (`::`) or closures, handled below.
                    pass
                if tok.text == ":":
                    prev = raw_toks[idx - 1].text if idx > 0 else ""
                    nxt = raw_toks[idx + 1].text if idx + 1 < len(raw_toks) else ""
                    if prev == ":" or nxt == ":":
                        continue
                    colon = idx
                    break
            if colon is None:
                params.append(Param(raw, None, "parameter without a type"))
                continue
            pattern = raw_toks[:colon]
            pat_names = [tok.text for tok in pattern if tok.kind == "ident" and tok.text != "mut"]
            extra = [tok.text for tok in pattern if tok.kind == "punct" and tok.text not in ("&", "mut")]
            pat_error = None
            if len(pat_names) != 1 or extra or any(tok.kind != "ident" for tok in pattern if tok.text != "mut"):
                pat_error = "non-identifier parameter pattern"
            param_name = pat_names[0] if pat_names and pat_error is None else None
            params.append(Param(raw, param_name, pat_error))

        if receiver is None and not params:
            # No receiver and no params: still an associated function.
            pass
        # If the first segment was not a receiver and there are no params but receiver is None, associated.
        # `params` may be empty for `fn new()`.

        attrs_error = None
        for attr in attrs:
            root = self.attribute_root(attr)
            if root == "inline":
                continue
            if root not in SAFE_ATTRIBUTE_ROOTS:
                attrs_error = f"unsupported attribute: {attr}"
                break
            attr_toks = lex(attr)
            dep = forbidden_in_tokens(attr_toks, 0, len(attr_toks), tuple(self.forbidden))
            if dep:
                attrs_error = f"upstream dependency in attribute: {dep}"
                break

        ret_text = self.source_span(ret_tokens[0].start, ret_tokens[-1].end) if ret_tokens else None
        sig_tokens = self.tokens[fn_i:end]
        if has_generics or has_where:
            self.generic_items.append(("method", name))
        return Method(
            name=name,
            vis=vis,
            docs=docs,
            attrs=attrs,
            receiver=receiver,
            receiver_text=receiver_text,
            params=params,
            ret=ret_text,
            has_generics=has_generics,
            has_where=has_where,
            modifiers=modifiers,
            attrs_error=attrs_error,
            sig_tokens=sig_tokens,
            src=self.src,
            forbidden=tuple(sorted(self.forbidden)),
        ), end

    def source_span(self, start: int, end: int) -> str:
        return self.src[start:end].strip()

    def classify_receiver(self, toks: list[Token], raw: str) -> tuple[str, str] | None:
        texts = [tok.text for tok in toks]
        if "self" not in texts:
            return None
        # Typed receiver: self: Type
        if len(texts) >= 2 and texts[1] == ":" and texts[0] == "self":
            return ("typed", raw)
        if texts == ["self"] or texts == ["mut", "self"]:
            return ("owned", raw)
        # &self, &mut self, &'a self, &'a mut self
        if texts and texts[0] == "&":
            rest = texts[1:]
            if rest and toks[1].kind == "lifetime":
                rest = rest[1:]
            if rest == ["self"]:
                return ("shared", raw)
            if rest == ["mut", "self"]:
                return ("mut", raw)
        return ("typed", raw)

    @staticmethod
    def attribute_root(attr: str) -> str:
        rest = attr.lstrip("#").lstrip("!").lstrip().lstrip("[")
        if not rest:
            return ""
        if rest.startswith("::"):
            rest = rest[2:]
        root = []
        for ch in rest:
            if ch.isalnum() or ch == "_":
                root.append(ch)
            else:
                break
        return "".join(root)

    def finish(self) -> Extraction:
        stripped = sum(1 for s in self.structs if s.body_kind == "brace")
        return Extraction(
            self.label,
            self.structs,
            self.impls,
            self.uses,
            self.struct_issues,
            self.impl_issues,
            stripped,
            self.generic_items,
            self.pub_uses,
        )


def parse_source(src: str, label: str) -> Extraction:
    parser = Parser(src, label)
    parser.parse_scope(0, len(parser.tokens))
    return parser.finish()


# ---------------------------------------------------------------- extraction


@dataclasses.dataclass
class Generated:
    text: str
    extracted: list[tuple[str, list[str]]]
    unsupported: list[tuple[str, str, str]]
    skipped_structs: list[tuple[str, str]]
    overrideable: bool


def method_unsupported(method: Method, src: str) -> str | None:
    if method.attrs_error:
        return method.attrs_error
    for mod in method.modifiers:
        if mod == "async":
            return "async method (not dyn-compatible)"
        if mod == "const":
            return "const method"
        if mod == "unsafe":
            return "unsafe method"
        if mod == "extern":
            return "extern method"
        if mod == "default":
            return "default method"
    if method.receiver is None:
        return "associated function (no self receiver)"
    if method.receiver == "typed":
        return "typed self receiver"
    if method.has_generics:
        return "generic method (not dyn-compatible)"
    if method.has_where:
        return "where clause"
    for param in method.params:
        if param.pattern_error:
            return param.pattern_error
        if param.name is None:
            return "non-identifier parameter pattern"
    # `impl Trait` in parameter or return position is not dyn-compatible.
    sig_text = method_signature_text(method)
    if "impl " in " ".join(sig_text.split()):
        return "impl Trait in signature"
    sig_toks = lex(sig_text)
    dep = forbidden_in_tokens(sig_toks, 0, len(sig_toks), method.forbidden)
    if dep:
        return f"upstream dependency in signature: {dep}"
    # Self replacement must not leave `Self` in an associated type conflict; nothing else to reject.
    return None


def method_signature_text(method: Method) -> str:
    """The original signature (without docs/attrs/body) rendered from the token slice."""
    # Reconstruct from the tokens of the method, from `fn` through the return type.
    toks = method.sig_tokens
    # Find `fn` keyword then the params/ret before the body or `;`.
    fn_idx = next(i for i, tok in enumerate(toks) if tok.kind == "ident" and tok.text == "fn")
    j = fn_idx
    parts: list[str] = []
    # Build token text with safe spacing: use original source span offsets.
    p = toks[j].start
    end_pos = toks[j].end
    i = j
    while i < len(toks):
        tok = toks[i]
        if tok.kind == "comment":
            i += 1
            continue
        if tok.text in ("{", ";"):
            break
        end_pos = tok.end
        i += 1
    # Good enough for dependency/impl checks and parsing.
    text = method.src[toks[fn_idx].start:end_pos]
    return text


def render_imports(uses: list[str]) -> list[str]:
    return uses


def render_generated(extraction: Extraction, struct_filter: str | None = None, include_empty: bool = False) -> Generated:
    src = ""
    structs_by_name = {s.name: s for s in extraction.structs}
    methods_by_struct: dict[str, list[Method]] = {}
    for block in extraction.impls:
        if block.supported_header:
            methods_by_struct.setdefault(block.target, []).extend(block.methods)

    extracted: list[tuple[str, list[str]]] = []
    unsupported: list[tuple[str, str, str]] = []
    skipped_structs: list[tuple[str, str]] = []
    out_structs: list[tuple[StructInfo, list[tuple[Method, str]]]] = []

    seen_methods: set[tuple[str, str]] = set()
    for sinfo in extraction.structs:
        if struct_filter and sinfo.name != struct_filter:
            continue
        if sinfo.body_kind != "brace":
            skipped_structs.append((sinfo.name, f"{sinfo.body_kind} struct (only braced structs are extracted)"))
            continue
        if sinfo.has_generics:
            skipped_structs.append((sinfo.name, "generic struct"))
            continue
        if sinfo.has_where:
            skipped_structs.append((sinfo.name, "struct with a where clause"))
            continue
        methods = methods_by_struct.get(sinfo.name, [])
        good: list[tuple[Method, str]] = []
        for method in methods:
            key = (sinfo.name, method.name)
            if key in seen_methods:
                unsupported.append((sinfo.name, method.name, "duplicate method name in another impl block"))
                continue
            seen_methods.add(key)
            reason = method_unsupported(method, src)
            if reason:
                unsupported.append((sinfo.name, method.name, reason))
            else:
                good.append((method, sinfo.name))
        if not good and not include_empty:
            skipped_structs.append((sinfo.name, "no supported instance methods"))
            continue
        extracted.append((sinfo.name, [m.name for m, _ in good]))
        out_structs.append((sinfo, good))

    # Impl blocks that target a struct not in this file.
    known = set(structs_by_name)
    for block in extraction.impls:
        if block.supported_header and block.target not in known:
            for method in block.methods:
                unsupported.append((block.target, method.name, "impl target is not defined in this file"))

    overrideable = bool(extraction.generic_items)
    lines: list[str] = []
    lines.append(f"// @generated by scripts/extract.py from {extraction.source_label}; do not edit.")
    if overrideable:
        lines.append("// @overrideable: generic items are not shimmed here; the implementor may replace this file.")
    if extraction.uses:
        lines.extend(extraction.uses)
        lines.append("")
    for sinfo, good in out_structs:
        trait_name = f"{sinfo.name}Impl"
        vis = sinfo.vis
        trait_vis = vis if vis else ""
        wrapper_vis = vis if vis else ""
        for doc in sinfo.docs:
            lines.append(doc)
        if trait_vis:
            lines.append(f"{trait_vis} trait {trait_name}: Send + Sync {{")
        else:
            lines.append(f"trait {trait_name}: Send + Sync {{")
        for method, _ in good:
            for doc in method.docs:
                lines.append(f"    {doc}")
            for attr in method.attrs:
                root = Parser.attribute_root(attr)
                if root == "inline":
                    continue
                lines.append(f"    {attr}")
            params_sig = [render_trait_param(p, sinfo.name) for p in method.params]
            if params_sig:
                trait_params = "&self, " + ", ".join(params_sig)
            else:
                trait_params = "&self"
            ret = replace_self(method.src, lex(method.ret or ""), 0, len(lex(method.ret or "")), sinfo.name) if method.ret else ""
            # Simpler and reliable: replace whole-word Self in the return string via lexer spans.
            if method.ret:
                ret = replace_self_in_text(method.ret, sinfo.name)
            ret_part = f" -> {ret}" if ret else ""
            lines.append(f"    fn {method.name}({trait_params}){ret_part};")
        lines.append("}")
        lines.append("")
        for doc in sinfo.docs:
            lines.append(doc)
        if wrapper_vis:
            lines.append(f"{wrapper_vis} struct {sinfo.name} {{")
        else:
            lines.append(f"struct {sinfo.name} {{")
        lines.append(f"    implementation: &'static dyn {trait_name},")
        lines.append("}")
        lines.append("")
        construct_vis = vis + " " if vis else ""
        lines.append(f"impl {sinfo.name} {{")
        lines.append(f"    {construct_vis}fn construct(implementation: &'static dyn {trait_name}) -> Self {{")
        lines.append("        Self { implementation }")
        lines.append("    }")
        lines.append("}")
        lines.append("")
        lines.append(f"impl {sinfo.name} {{")
        for method, _ in good:
            for doc in method.docs:
                lines.append(f"    {doc}")
            for attr in method.attrs:
                root = Parser.attribute_root(attr)
                if root == "inline":
                    continue
                lines.append(f"    {attr}")
            lines.append("    #[inline]")
            params_sig = [render_wrapper_param(p) for p in method.params]
            receiver = method.receiver_text or "&self"
            sig_params = receiver + (", " + ", ".join(params_sig) if params_sig else "")
            ret = method.ret
            ret_part = f" -> {ret}" if ret else ""
            vis_prefix = (method.vis + " ") if method.vis else ""
            lines.append(f"    {vis_prefix}fn {method.name}({sig_params}){ret_part} {{")
            args = ", ".join(p.name for p in method.params if p.name)
            lines.append(f"        self.implementation.{method.name}({args})")
            lines.append("    }")
        lines.append("}")
        lines.append("")

    text = "\n".join(lines).rstrip() + "\n"
    guard_isolation(text, extraction.source_label)
    return Generated(text, extracted, unsupported, skipped_structs, overrideable)


def replace_self_in_text(text: str, replacement: str) -> str:
    if not text:
        return ""
    toks = lex(text)
    return replace_self(text, toks, 0, len(toks), replacement)


def strip_param_mut(text: str) -> str:
    stripped = text.lstrip()
    if stripped.startswith("mut ") or stripped.startswith("mut\t") or stripped.startswith("mut\n"):
        return stripped[3:].lstrip()
    if stripped == "mut":
        return stripped[3:]
    return text


def render_trait_param(param: Param, struct_name: str) -> str:
    return replace_self_in_text(strip_param_mut(param.text), struct_name)


def render_wrapper_param(param: Param) -> str:
    return strip_param_mut(param.text)


def guard_isolation(text: str, label: str) -> None:
    toks = lex(text)
    for i, tok in enumerate(toks):
        if tok.kind != "ident" or tok.text not in FORBIDDEN_DEPS:
            continue
        # Allow only if it is a doc/comment (handled above by kind) — any identifier is a leak.
        raise ExtractError(f"{label}: generated code still names forbidden dependency {tok.text!r}")


# ---------------------------------------------------------------- CLI


OVERRIDEABLE_BEGIN = "<!-- overrideable:begin -->"
OVERRIDEABLE_END = "<!-- overrideable:end -->"


def display_source_path(path: Path) -> str:
    text = path.as_posix()
    if text.startswith("vendor/"):
        return text[len("vendor/"):]
    if text.startswith("./"):
        return text[2:]
    return text


def crate_source_for_root(path: Path) -> CrateSource | None:
    try:
        rel = path.resolve().relative_to(REPO_ROOT).as_posix()
    except ValueError:
        return None
    for config in CRATE_SOURCES.values():
        if rel == config.source:
            return config
    return None


def generic_summary(extraction: Extraction) -> str:
    kinds = []
    for kind in ("struct", "impl", "method"):
        if any(item_kind == kind for item_kind, _ in extraction.generic_items):
            kinds.append(f"generic {kind}")
    return ", ".join(kinds)


def cmd_overrideable(args: argparse.Namespace) -> int:
    entries: list[tuple[str, str]] = []
    for raw in args.paths:
        config = crate_source_for_root(Path(raw))
        if config is not None:
            try:
                generator = TreeGenerator(REPO_ROOT / config.source, config)
            except ExtractError as error:
                print(f"error  {error}", file=sys.stderr)
                return 2
            for rel in generator.included:
                if rel == "lib.rs":
                    continue
                extraction = generator.parsed[rel]
                if extraction.generic_items:
                    entries.append((f"{config.name}/src/{rel}", generic_summary(extraction)))
            continue
        for path in iter_rust_paths([raw]):
            if not path.is_file():
                print(f"error  not a file: {path}", file=sys.stderr)
                return 2
            try:
                extraction = parse_source(path.read_text(encoding="utf-8"), path.as_posix())
            except ExtractError as error:
                print(f"error  {path}: {error}", file=sys.stderr)
                return 2
            if extraction.generic_items:
                entries.append((display_source_path(path), generic_summary(extraction)))
    entries.sort()
    if not args.readme:
        for path, _ in entries:
            print(path)
        return 0
    readme = Path(args.readme)
    text = readme.read_text(encoding="utf-8")
    lines = [
        "## Overrideable files",
        "",
        "Generated files that contain generic items this extractor cannot turn into an object-safe trait. Each",
        "generated file carries `// @overrideable`, and the implementor may replace the whole file. Regenerate this",
        "list with `just overrideable-list`.",
        "",
        OVERRIDEABLE_BEGIN,
    ]
    for path, summary in entries:
        lines.append(f"- `{path}` — {summary}")
    lines.append(OVERRIDEABLE_END)
    block = "\n".join(lines)
    if OVERRIDEABLE_BEGIN in text and OVERRIDEABLE_END in text:
        start = text.index(OVERRIDEABLE_BEGIN)
        end = text.index(OVERRIDEABLE_END) + len(OVERRIDEABLE_END)
        # Keep a heading before the markers if the section already exists; replace between markers.
        start = text.rfind("## Overrideable files", 0, start)
        if start < 0:
            start = text.index(OVERRIDEABLE_BEGIN)
        text = text[:start].rstrip() + "\n\n" + block + text[end:]
    else:
        text = text.rstrip() + "\n\n" + block + "\n"
    readme.write_text(text, encoding="utf-8")
    print(f"wrote {len(entries)} overrideable files to {readme}")
    return 0



# ---------------------------------------------------------------- crate generation

COMMON_STD = {
    "Duration": "std::time::Duration",
    "Instant": "std::time::Instant",
    "SystemTime": "std::time::SystemTime",
    "Path": "std::path::Path",
    "PathBuf": "std::path::PathBuf",
    "OsStr": "std::ffi::OsStr",
    "OsString": "std::ffi::OsString",
    "SocketAddr": "std::net::SocketAddr",
    "Shutdown": "std::net::Shutdown",
}
PLATFORM_BAD = set(
    "windows android darwin macos ios freebsd netbsd openbsd dragonfly wasi emscripten hermit redox solaris illumos aix haiku horizon nto vita vxworks espidf".split()
)
PRELUDE_TYPES = set(
    "Self self str bool char i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 Option Result Vec String Box Pin "
    "Copy Clone Debug Default Eq PartialEq Ord PartialOrd Hash Display Error From Into TryFrom TryInto Iterator IntoIterator "
    "Extend Fn FnMut FnOnce Send Sync Sized Unpin Drop ToOwned ToString AsRef AsMut Future Some None Ok Err".split()
)
RUST_KEYWORDS = set(
    "fn mut ref dyn impl for where as in const unsafe extern move async await true false let if else match return type "
    "struct enum trait union mod use pub crate super self Self std core alloc".split()
)
# Features of work: io-util, net, rt-multi-thread, time, plus sync required transitively by tokio-util's `rt`.
SKIP_SOURCE_PREFIXES = (
    "fs/",
    "fs.rs",
    "process/",
    "signal/",
    "macros/",
    "loom/",
    "runtime/metrics/",
    "runtime/tests/",
    "runtime/time_alt/",
    "runtime/dump.rs",
    "runtime/io/driver/uring.rs",
    "io/uring/",
    "io/bsd/",
    "io/stdin.rs",
    "io/stdout.rs",
    "io/stderr.rs",
    "io/stdio_common.rs",
    "net/windows/",
)
# tokio-util with only the `rt` feature: codec, compat, io, net, time, udp and tracing are feature-gated off, and
# `join-map` is not enabled.
TOKIO_UTIL_SKIP_SOURCE_PREFIXES = (
    "cfg.rs",
    "loom.rs",
    "codec/",
    "compat.rs",
    "io/",
    "net/",
    "time/",
    "udp/",
    "tracing.rs",
    "task/join_map.rs",
    "sync/tests/",
    "util/",
)
# tokio-rustls's `common` module is private implementation detail.
TOKIO_RUSTLS_SKIP_SOURCE_PREFIXES = ("common/",)
GENERATED_FORMAT = 1


@dataclasses.dataclass(frozen=True)
class CrateSource:
    name: str
    source: str
    out: str
    skip_prefixes: tuple[str, ...]


CRATE_SOURCES = {
    "tokio": CrateSource("tokio", "vendor/tokio/src", "tokio/src", SKIP_SOURCE_PREFIXES),
    "tokio-util": CrateSource("tokio-util", "vendor/tokio-util/src", "tokio-util/src", TOKIO_UTIL_SKIP_SOURCE_PREFIXES),
    "tokio-rustls": CrateSource("tokio-rustls", "vendor/tokio-rustls/src", "tokio-rustls/src", TOKIO_RUSTLS_SKIP_SOURCE_PREFIXES),
}


def keep_source_path(rel: str, crate: str = "tokio") -> bool:
    config = CRATE_SOURCES[crate]
    if any(rel == prefix or rel.startswith(prefix) for prefix in config.skip_prefixes):
        return False
    if "/windows" in rel or rel.endswith("windows.rs"):
        return False
    if "/tests/" in rel or rel.endswith("mocks.rs") or rel == "runtime/tests.rs":
        return False
    return True


def path_module(parts: tuple[str, ...] | list[str]) -> tuple[str, ...]:
    parts = list(parts)
    if parts == ["lib"]:
        return ()
    if parts and parts[-1] in ("mod", "lib"):
        return tuple(parts[:-1])
    return tuple(parts)


def rel_module_path(rel: str) -> tuple[str, ...]:
    return path_module(rel[:-3].split("/"))


def std_path_ok(path: list[str]) -> bool:
    return not any(seg in PLATFORM_BAD for seg in path)


def parse_use_statements(use_stmt: str) -> list[tuple[list[str], str]]:
    """Parse a `use` statement into (path segments, bound alias).`"""
    toks = [t for t in lex(use_stmt) if t.kind != "comment"]
    i = 0
    if i < len(toks) and toks[i].kind == "ident" and toks[i].text == "pub":
        i += 1
        if i < len(toks) and toks[i].text == "(":
            end = skip_group(toks, i)
            i = end
    elif i < len(toks) and toks[i].kind == "ident" and toks[i].text == "use":
        pass
    if i < len(toks) and toks[i].kind == "ident" and toks[i].text == "use":
        i += 1
    # Skip a leading `::`.
    if i + 1 < len(toks) and toks[i].text == ":" and toks[i + 1].text == ":":
        i += 2
    items: list[tuple[list[str], str]] = []

    def parse_tree(i: int, prefix: list[str]) -> tuple[list[tuple[list[str], str]], int]:
        segs: list[str] = []
        while i < len(toks):
            tok = toks[i]
            if tok.kind == "ident":
                if tok.text == "as":
                    break
                if tok.text == "use":
                    i += 1
                    continue
                segs.append(tok.text)
                i += 1
                if i + 1 < len(toks) and toks[i].text == ":" and toks[i + 1].text == ":":
                    i += 2
                    continue
                continue
            if tok.text == "{" or tok.text == "}" or tok.text == ",":
                break
            if tok.text == "*":
                i += 1
                return [([*prefix, *segs, "*"], "*")], i
            i += 1
        if i < len(toks) and toks[i].text == "as":
            i += 1
            alias = toks[i].text if i < len(toks) else "_"
            i += 1
            toks_advance = i
            i = toks_advance
            return [([*prefix, *segs], alias)], i
        if i < len(toks) and toks[i].text == "{":
            i += 1
            out: list[tuple[list[str], str]] = []
            while i < len(toks) and toks[i].text != "}":
                if toks[i].text == ",":
                    i += 1
                    continue
                before = i
                sub, i = parse_tree(i, [*prefix, *segs])
                out.extend(sub)
                if i == before:
                    i += 1
            if i < len(toks) and toks[i].text == "}":
                i += 1
            return out, i
        if segs:
            if segs[-1] == "self":
                path = [*prefix, *segs[:-1]]
                alias = path[-1] if path else "self"
                return [(path, alias)], i
            return [([*prefix, *segs], segs[-1])], i
        if i < len(toks) and toks[i].text not in ("}", ","):
            return [], i + 1
        return [], i

    while i < len(toks):
        if toks[i].text == ",":
            i += 1
            continue
        if toks[i].text == ";":
            break
        before = i
        sub, i = parse_tree(i, [])
        items.extend(sub)
        if i == before:
            i += 1
    return items


def local_type_names(src: str) -> set[str]:
    toks = lex(src)
    names: set[str] = set()
    for i, tok in enumerate(toks):
        if tok.kind == "ident" and tok.text in ("struct", "enum", "type", "trait", "union"):
            j = skip_comments(toks, i + 1)
            if j < len(toks) and toks[j].kind == "ident":
                names.add(toks[j].text)
    return names


def signature_type_idents(method: Method) -> set[str]:
    """Identifiers used as types in a method signature (parameter names and path tails excluded)."""
    texts: list[str] = []
    for param in method.params:
        toks = lex(param.text)
        # find the first single ':' (not '::')
        colon = None
        for idx, tok in enumerate(toks):
            if tok.text != ":":
                continue
            prev = toks[idx - 1].text if idx > 0 else ""
            nxt = toks[idx + 1].text if idx + 1 < len(toks) else ""
            if prev == ":" or nxt == ":":
                continue
            colon = idx
            break
        if colon is not None:
            texts.append(" ".join(t.text for t in toks[colon + 1:]))
    if method.ret:
        texts.append(method.ret)
    out: set[str] = set()
    for text in texts:
        toks = [t for t in lex(text) if t.kind == "ident"]
        for idx, tok in enumerate(toks):
            name = tok.text
            if name in RUST_KEYWORDS or name in ("u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize", "f32", "f64", "bool", "char", "str", "Self"):
                continue
            prev = toks[idx - 1].text if idx > 0 else ""
            if prev == ":":
                # A path tail: check whether the token before that is also ':'
                if idx > 1 and toks[idx - 2].text == ":":
                    continue
            out.add(name)
    return out


def signature_text(method: Method) -> str:
    return (method.ret or "") + " " + " ".join(param.text for param in method.params)


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


class TreeGenerator:
    def __init__(self, source_root: Path, config: CrateSource):
        if not source_root.is_dir():
            raise ExtractError(f"vendored source directory is missing: {source_root} (run `just vendor-sync {config.name}`)")
        self.source_root = source_root
        self.config = config
        self.parsed: dict[str, Extraction] = {}
        self.defs: dict[tuple[str, ...], set[str]] = {}
        self.local_names: dict[str, set[str]] = {}
        self.public_structs: dict[str, list[StructInfo]] = {}
        self.reexports: dict[tuple[str, ...], dict[str, tuple]] = {}
        self.public_reexports: dict[tuple[str, ...], set[str]] = {}
        self.reexport_entries: dict[str, list[tuple[str, tuple]]] = {}
        self.report: list[tuple[str, str, str]] = []

        for path in sorted(source_root.rglob("*.rs")):
            rel = path.relative_to(source_root).as_posix()
            if not keep_source_path(rel, config.name):
                continue
            src = path.read_text(encoding="utf-8")
            ex = parse_source(src, f"{config.source}/{rel}")
            self.local_names[rel] = local_type_names(src)
            # Deduplicate methods per (target, name) across impl blocks.
            seen: set[tuple[str, str]] = set()
            for block in ex.impls:
                if not block.supported_header:
                    continue
                kept = []
                for method in block.methods:
                    key = (block.target, method.name)
                    if key in seen:
                        continue
                    seen.add(key)
                    kept.append(method)
                block.methods = kept
            ex.structs = [
                s
                for s in ex.structs
                if s.vis == "pub" and s.body_kind == "brace" and not s.has_generics and not s.has_where
            ]
            self.parsed[rel] = ex
            self.public_structs[rel] = list(ex.structs)
            mp = rel_module_path(rel)
            names = self.defs.setdefault(mp, set())
            for s in ex.structs:
                names.add(s.name)
                names.add(s.name + "Impl")
        self.modules = {rel_module_path(rel): rel for rel in self.parsed}
        self._collect_reexports()
        self.included = self._included_files()

    def _resolve_abs(self, abs_path: list[str]) -> tuple | None:
        if not abs_path:
            return None
        parent = tuple(abs_path[:-1])
        leaf = abs_path[-1]
        if leaf in self.defs.get(parent, set()):
            return ("crate", parent, leaf)
        reexp = self.reexports.get(parent, {})
        if leaf in reexp:
            return reexp[leaf]
        return None

    def _resolve_from(self, current: tuple[str, ...], full_path: list[str]) -> tuple | None:
        if not full_path:
            return None
        root = full_path[0]
        if root in ("std", "core", "alloc"):
            if not std_path_ok(full_path):
                return None
            return ("std", full_path)
        if root == "crate":
            return self._resolve_abs(full_path[1:])
        if root == "self":
            return self._resolve_abs(list(current) + full_path[1:])
        if root in ("super", "super"):
            cnt = 0
            rest = list(full_path)
            while rest and rest[0] == "super":
                cnt += 1
                rest = rest[1:]
            base = list(current)
            if cnt > len(base):
                return None
            return self._resolve_abs(base[:len(base) - cnt] + rest)
        if root in ("super",):
            return None
        # Unqualified path: relative to the current module.
        return self._resolve_abs(list(current) + full_path)

    def _collect_reexports(self) -> None:
        for _ in range(4):
            changed = False
            for rel, ex in self.parsed.items():
                current = rel_module_path(rel)
                for stmt in ex.pub_uses:
                    is_public = stmt.startswith("pub use ")
                    for full_path, alias in parse_use_statements(stmt):
                        if alias == "_" or alias == "*" or not full_path or full_path[-1] == "*":
                            continue
                        resolved = self._resolve_from(current, full_path)
                        if resolved is None:
                            continue
                        if alias in self.defs.get(current, set()):
                            continue
                        existing = self.reexports.setdefault(current, {})
                        if existing.get(alias) != resolved:
                            existing[alias] = resolved
                            changed = True
                        if is_public:
                            self.public_reexports.setdefault(current, set()).add(alias)
            if not changed:
                break
        self.reexport_entries = {}
        for current, mapping in self.reexports.items():
            self.reexport_entries[current] = sorted(mapping.items())

    def _included_files(self) -> list[str]:
        included: set[str] = {"lib.rs"}
        mod_file = self.modules
        for rel in self.parsed:
            if not self.public_structs.get(rel):
                continue
            included.add(rel)
            mp = rel_module_path(rel)
            for k in range(len(mp)):
                sub = mp[:k]
                if sub in mod_file:
                    included.add(mod_file[sub])
        # Parent modules needed by re-exports also need a module file.
        for current in self.reexports:
            if current in mod_file:
                included.add(mod_file[current])
                for k in range(len(current)):
                    sub = current[:k]
                    if sub in mod_file:
                        included.add(mod_file[sub])
        # Any parent file of an included child.
        for rel in list(included):
            mp = rel_module_path(rel)
            for k in range(len(mp)):
                sub = mp[:k]
                if sub in mod_file:
                    included.add(mod_file[sub])
        return sorted(included)

    def resolve_use_line(self, stmt: str, current: tuple[str, ...]) -> tuple[bool, set[str]]:
        items = parse_use_statements(stmt)
        if not items:
            return False, set()
        ok = True
        bound: set[str] = set()
        for full_path, alias in items:
            bound.add(alias)
            if alias in ("_", "*") or not full_path or full_path[-1] == "*":
                ok = False
                continue
            if self._resolve_from(current, full_path) is None:
                ok = False
        return ok, bound

    def _reexport_lines(self, current: tuple[str, ...], public_only: bool = False) -> list[str]:
        lines: list[str] = []
        public = self.public_reexports.get(current, set())
        for alias, resolved in self.reexport_entries.get(current, []):
            if public_only and alias not in public:
                continue
            if resolved[0] == "std":
                path = "::".join(resolved[1])
                lines.append(f"pub use {path};")
            elif resolved[0] == "crate":
                module = resolved[1]
                leaf = resolved[2]
                prefix = "crate" + ("::" + "::".join(module) if module else "")
                if alias == leaf:
                    lines.append(f"pub use {prefix}::{leaf};")
                else:
                    lines.append(f"pub use {prefix}::{leaf} as {alias};")
        return lines

    def generate(self) -> tuple[dict[str, str], list[tuple[str, str, str]]]:
        outputs: dict[str, str] = {}
        skipped: list[tuple[str, str, str]] = []
        for rel in self.included:
            if rel == "lib.rs":
                continue
            ex = self.parsed[rel]
            current = rel_module_path(rel)
            # Resolve imports and collect bound/unavailable names.
            kept_uses: list[str] = []
            unavailable: set[str] = set()
            bound: set[str] = set()
            for stmt in ex.uses:
                ok, names = self.resolve_use_line(stmt, current)
                if ok:
                    kept_uses.append(stmt)
                    bound |= names
                else:
                    unavailable |= names
            known = set(PRELUDE_TYPES) | set(COMMON_STD) | set(self.defs.get(current, set()))
            known |= set(self.reexports.get(current, {}))
            known |= bound
            ex.uses = kept_uses
            used_common: set[str] = set()
            for block in ex.impls:
                if not block.supported_header:
                    continue
                kept_methods: list[Method] = []
                for method in block.methods:
                    types = signature_type_idents(method)
                    bad = types & unavailable
                    if bad:
                        skipped.append((rel, block.target, method.name, "unresolved import: " + ",".join(sorted(bad))))
                        continue
                    sig = signature_text(method)
                    if any(token in sig for token in ("crate::", "super::", "self::")):
                        skipped.append((rel, block.target, method.name, "relative crate path in signature"))
                        continue
                    unknown = set()
                    for ident in types:
                        if ident in known or ident in RUST_KEYWORDS or ident in PRELUDE_TYPES:
                            continue
                        if ident[0].isupper() or ident in self.local_names.get(rel, set()):
                            unknown.add(ident)
                    if unknown:
                        skipped.append((rel, block.target, method.name, "missing generated type: " + ",".join(sorted(unknown))))
                        continue
                    kept_methods.append(method)
                    used_common |= types & set(COMMON_STD)
                block.methods = kept_methods
            generated = render_generated(ex, include_empty=True)
            text = generated.text
            skipped.extend((rel, a, b, c) for a, b, c in generated.unsupported)
            if not generated.extracted and not text.startswith("// @"):
                text = "// @generated by scripts/extract.py; do not edit.\n"
            # Add standard imports for common std types used in signatures and not bound.
            existing_bound = set()
            for line in text.splitlines():
                if line.startswith("use "):
                    for tok in lex(line):
                        if tok.kind == "ident":
                            existing_bound.add(tok.text)
            auto: list[str] = []
            for name in sorted(used_common - existing_bound - set(self.defs.get(current, set())) - set(self.reexports.get(current, {}))):
                auto.append(f"use {COMMON_STD[name]};")
            reexports = self._reexport_lines(current)
            if auto or reexports:
                lines = text.splitlines()
                insert_at = 0
                while insert_at < len(lines) and (lines[insert_at].startswith("// @") or lines[insert_at].startswith("use ") or not lines[insert_at].strip()):
                    insert_at += 1
                lines[insert_at:insert_at] = auto + ([""] if auto and reexports else []) + reexports + ([""] if (auto or reexports) else [])
                text = "\n".join(lines) + "\n"
            if not generated.extracted and not reexports:
                # Keep only the generated/overrideable markers for an empty module.
                text = "".join(line + "\n" for line in generated.text.splitlines() if line.startswith("// @"))
            outputs[rel] = text

        # Module declarations.
        children: dict[str, list[str]] = {}
        for rel in self.included:
            if rel == "lib.rs":
                continue
            mp = rel_module_path(rel)
            if not mp:
                continue
            parent = mp[:-1]
            if not parent:
                parent_rel = "lib.rs"
            else:
                parent_rel = None
                for cand in ("/".join(parent) + "/mod.rs", "/".join(parent) + ".rs"):
                    if cand in self.included:
                        parent_rel = cand
                        break
                if parent_rel is None:
                    continue
            children.setdefault(parent_rel, []).append(mp[-1])
        for parent_rel, names in children.items():
            if parent_rel == "lib.rs":
                continue
            decls = "\n".join(f"pub mod {name};" for name in sorted(set(names)))
            outputs[parent_rel] = outputs[parent_rel].rstrip() + "\n\n" + decls + "\n"

        top = sorted(set(children.get("lib.rs", [])))
        lib_lines = [
            f"// @generated by scripts/extract.py from {self.config.source}; do not edit.",
            "#![allow(",
            "    dead_code,",
            "    deprecated,",
            "    missing_docs,",
            "    unreachable_pub,",
            "    unexpected_cfgs,",
            "    unused_imports,",
            "    unused_mut,",
            "    unused_variables,",
            "    clippy::module_inception,",
            "    clippy::mut_from_ref,",
            "    clippy::wrong_self_convention",
            ")]",
            "",
        ]
        for name in top:
            lib_lines.append(f"pub mod {name};")
        root_reexports = self._reexport_lines((), public_only=True)
        if root_reexports:
            lib_lines.append("")
            lib_lines.extend(root_reexports)
        outputs["lib.rs"] = "\n".join(lib_lines) + "\n"
        guard_isolation(outputs["lib.rs"], "generated lib.rs")
        return outputs, skipped


def format_rust_text(repo: Path, text: str, label: str) -> str:
    config = repo / "rustfmt.toml"
    args = ["rustfmt", "--edition", "2021", "--emit", "stdout"]
    if config.is_file():
        args.extend(["--config-path", str(config)])
    result = subprocess.run(args, input=text, text=True, capture_output=True)
    if result.returncode != 0:
        raise ExtractError(f"rustfmt failed on generated {label}: {result.stderr.strip()}")
    return result.stdout


def format_outputs(repo: Path, outputs: dict[str, str]) -> dict[str, str]:
    formatted: dict[str, str] = {}
    for rel, text in outputs.items():
        if rel.endswith(".rs"):
            formatted[rel] = format_rust_text(repo, text, rel)
        else:
            formatted[rel] = text
    return formatted


def render_generated_manifest(files: dict[str, str], source: str) -> str:
    lines = [
        "# Managed by scripts/extract.py. Do not edit by hand.",
        f"format = {GENERATED_FORMAT}",
        f'source = "{source}"',
        "",
        "[files]",
    ]
    for rel in sorted(files):
        lines.append(f'"{rel}" = "{sha256_text(files[rel])}"')
    lines.append("")
    return "\n".join(lines)


def load_generated_manifest(path: Path) -> dict:
    if not path.is_file():
        return {}
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError:
        return {}
    if data.get("format") != GENERATED_FORMAT:
        return {}
    files = data.get("files")
    return files if isinstance(files, dict) else {}


def generate_tree(repo: Path, crate: str, out_dir: Path | None = None) -> tuple[int, int, int, list[tuple[str, str, str]]]:
    config = CRATE_SOURCES[crate]
    source = repo / config.source
    out = out_dir or repo / config.out
    generator = TreeGenerator(source, config)
    outputs, skipped = generator.generate()
    outputs = format_outputs(repo, outputs)
    out.mkdir(parents=True, exist_ok=True)
    manifest_path = out / "GENERATED.toml"
    old_manifest = load_generated_manifest(manifest_path)
    written = 0
    for rel, text in outputs.items():
        dest = out / rel
        if dest.is_file() and dest.read_text(encoding="utf-8") == text:
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(text, encoding="utf-8")
        written += 1
    removed = 0
    for rel in old_manifest:
        if rel in outputs:
            continue
        stale = out / rel
        if stale.is_file():
            stale.unlink()
            removed += 1
    for path in sorted((p for p in out.rglob("*") if p.is_dir()), reverse=True):
        if path == out / "examples":
            continue
        if not any(path.iterdir()):
            path.rmdir()
    manifest_path.write_text(render_generated_manifest(outputs, config.source), encoding="utf-8")
    return len(outputs), written, removed, skipped


def check_generated_tree(repo: Path, crate: str, out_dir: Path | None = None) -> list[str]:
    config = CRATE_SOURCES[crate]
    source = repo / config.source
    out = out_dir or repo / config.out
    generator = TreeGenerator(source, config)
    outputs, _ = generator.generate()
    outputs = format_outputs(repo, outputs)
    issues: list[str] = []
    manifest_path = out / "GENERATED.toml"
    manifest = load_generated_manifest(manifest_path)
    if not manifest:
        issues.append(f"missing or unreadable generated manifest: {manifest_path}")
    for rel in sorted(outputs):
        path = out / rel
        if not path.is_file():
            issues.append(f"missing generated file: {path}")
            continue
        actual = path.read_text(encoding="utf-8")
        if actual != outputs[rel]:
            issues.append(f"stale generated file: {path} (run `just generate`)")
        if manifest and manifest.get(rel) != sha256_text(outputs[rel]):
            if not any(issue.endswith(str(path)) for issue in issues):
                issues.append(f"generated manifest hash mismatch: {rel}")
    for rel in sorted(manifest):
        if rel not in outputs:
            issues.append(f"extra generated file in manifest: {out / rel}")
    return issues


def selected_crates(crate: str | None) -> list[str]:
    return [crate] if crate else list(CRATE_SOURCES)


def cmd_generate(args: argparse.Namespace) -> int:
    repo = Path(args.repo).resolve() if args.repo else REPO_ROOT
    if args.out and not args.crate:
        print("error  --out needs --crate", file=sys.stderr)
        return 2
    try:
        for crate in selected_crates(args.crate):
            out = Path(args.out).resolve() if args.out else None
            total, written, removed, skipped = generate_tree(repo, crate, out)
            target = out or repo / CRATE_SOURCES[crate].out
            print(f"generated {crate}: {total} files into {target}: {written} written, {removed} removed, {len(skipped)} methods skipped")
            if args.report:
                for rel, target_name, method, reason in skipped:
                    print(f"  skipped {rel} {target_name}::{method}: {reason}")
    except ExtractError as error:
        print(f"error  {error}", file=sys.stderr)
        return 2
    return 0


def cmd_check_generated(args: argparse.Namespace) -> int:
    repo = Path(args.repo).resolve() if args.repo else REPO_ROOT
    if args.out and not args.crate:
        print("error  --out needs --crate", file=sys.stderr)
        return 2
    failed = False
    try:
        for crate in selected_crates(args.crate):
            out = Path(args.out).resolve() if args.out else None
            issues = check_generated_tree(repo, crate, out)
            if issues:
                failed = True
                for issue in issues:
                    print(f"todo  {crate}: {issue}")
            else:
                print(f"ok: generated {crate} crate source matches the extractor")
    except ExtractError as error:
        print(f"error  {error}", file=sys.stderr)
        return 2
    return 1 if failed else 0


def iter_rust_paths(paths: list[str]) -> list[Path]:
    result: list[Path] = []
    for raw in paths:
        path = Path(raw)
        if path.is_dir():
            result.extend(sorted(p for p in path.rglob("*.rs") if p.is_file()))
        else:
            result.append(path)
    return result


def cmd_report(args: argparse.Namespace) -> int:
    total_structs = 0
    total_extracted = 0
    total_unsupported = 0
    for path in iter_rust_paths(args.paths):
        if not path.is_file():
            print(f"error  not a file: {path}", file=sys.stderr)
            return 2
        rel = path.as_posix()
        try:
            extraction = parse_source(path.read_text(encoding="utf-8"), rel)
            generated = render_generated(extraction, args.struct_name)
        except ExtractError as error:
            print(f"error  {rel}: {error}", file=sys.stderr)
            return 2
        if not generated.extracted and not generated.unsupported and not generated.overrideable and not generated.skipped_structs:
            continue
        total_structs += len(generated.extracted)
        total_extracted += sum(len(methods) for _, methods in generated.extracted)
        total_unsupported += len(generated.unsupported)
        print(f"{rel}:")
        for name, methods in generated.extracted:
            print(f"  extracted {name}: {', '.join(methods) if methods else '(none)'}")
        for name, method, reason in generated.unsupported:
            print(f"  unsupported {name}::{method}: {reason}")
        for name, reason in generated.skipped_structs:
            print(f"  skipped {name}: {reason}")
        if generated.overrideable:
            print("  overrideable: generic items present (marked in output and listed in README.md)")
    print(f"total: {total_structs} structs, {total_extracted} methods extracted, {total_unsupported} methods unsupported")
    return 0


def cmd_emit(args: argparse.Namespace) -> int:
    path = Path(args.file)
    if not path.is_file():
        print(f"error  not a file: {path}", file=sys.stderr)
        return 2
    try:
        extraction = parse_source(path.read_text(encoding="utf-8"), args.file)
        generated = render_generated(extraction, args.struct_name)
    except ExtractError as error:
        print(f"error  {args.file}: {error}", file=sys.stderr)
        return 2
    if args.out:
        out = Path(args.out)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(generated.text, encoding="utf-8")
        print(f"wrote {out}: {len(generated.extracted)} structs")
    else:
        sys.stdout.write(generated.text)
    for name, method, reason in generated.unsupported:
        print(f"unsupported {name}::{method}: {reason}", file=sys.stderr)
    return 0


FIXTURE = """\
use std::io;

use mio::TcpStream as UpstreamStream;

/// A counter the shim exposes.
pub struct Counter {
    value: u32,
    stream: UpstreamStream,
}

impl Counter {
    /// Constructs a counter (associated, not extracted).
    pub fn new(value: u32) -> Self {
        Self { value, stream: unimplemented!() }
    }

    /// Returns the current value.
    pub fn value(&self) -> u32 {
        self.value
    }

    /// Adds `amount` to the value.
    pub fn add(&mut self, amount: u32) {
        self.value += amount;
    }

    /// Consumes the counter and returns its value.
    pub fn into_value(self) -> u32 {
        self.value
    }

    /// Returns a fresh copy (uses `Self` in the return type).
    pub fn duplicate(&self) -> Self {
        Self { value: self.value, stream: unimplemented!() }
    }

    /// Writes a message (crate-visible).
    pub(crate) fn secret(&self, text: &str) -> io::Result<()> {
        let _ = text;
        Ok(())
    }

    /// Not extracted: async methods are not dyn-compatible.
    pub async fn wait(&self) {}

    /// Not extracted: generic methods are not dyn-compatible.
    pub fn generic<T>(&self, _value: T) {}

    /// Not extracted: mentions an upstream dependency in its signature.
    pub fn uses_mio(&self, stream: UpstreamStream) {
        let _ = stream;
    }
}

impl std::fmt::Debug for Counter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Counter")
    }
}

/// A unit struct is left alone in this phase.
pub struct Empty;

/// A generic wrapper is marked overrideable rather than shimmed in this phase.
pub struct Wrapper<T> {
    inner: T,
}

impl<T> Wrapper<T> {
    pub fn new(inner: T) -> Self {
        Self { inner }
    }
}
"""


HARNESS = """\

struct Custom;

impl CounterImpl for Custom {
    fn value(&self) -> u32 {
        7
    }

    fn add(&self, amount: u32) {
        let _ = amount;
    }

    fn into_value(&self) -> u32 {
        9
    }

    fn duplicate(&self) -> Counter {
        Counter::construct(&CUSTOM)
    }

    fn secret(&self, _text: &str) -> io::Result<()> {
        Ok(())
    }
}

static CUSTOM: Custom = Custom;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapper_delegates() {
        let mut counter = Counter::construct(&CUSTOM);
        assert_eq!(counter.value(), 7);
        counter.add(2);
        assert_eq!(counter.duplicate().value(), 7);
        assert!(counter.secret("ok").is_ok());
        assert_eq!(std::mem::size_of::<Counter>(), std::mem::size_of::<&'static dyn CounterImpl>());
        assert_eq!(counter.into_value(), 9);
    }
}
"""


def run_self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="extract-test-") as tmp:
        base = Path(tmp)
        fixture = base / "fixture.rs"
        fixture.write_text(FIXTURE, encoding="utf-8")
        extraction = parse_source(FIXTURE, "fixture.rs")
        generated = render_generated(extraction)
        names = [name for name, _ in generated.extracted]
        assert names == ["Counter"], names
        methods = dict(generated.extracted)["Counter"]
        assert methods == ["value", "add", "into_value", "duplicate", "secret"], methods
        reasons = {(name, method): reason for name, method, reason in generated.unsupported}
        assert "associated function" in reasons[("Counter", "new")], reasons
        assert "async method" in reasons[("Counter", "wait")], reasons
        assert "generic method" in reasons[("Counter", "generic")], reasons
        assert "upstream dependency" in reasons[("Counter", "uses_mio")], reasons
        assert any("Empty" in name for name, _ in generated.skipped_structs), generated.skipped_structs
        assert generated.overrideable, generated.text
        assert "// @overrideable:" in generated.text, generated.text
        assert "mio" not in "\n".join(
            line for line in generated.text.splitlines() if not line.lstrip().startswith("//")
        ), generated.text
        assert "fn duplicate(&self) -> Counter;" in generated.text, generated.text
        assert "fn duplicate(&self) -> Self" in generated.text, generated.text
        assert "&'static dyn CounterImpl" in generated.text, generated.text
        assert "self.implementation.add(amount)" in generated.text, generated.text
        assert "fn value(&self) -> u32;" in generated.text, generated.text

        program = base / "program.rs"
        program.write_text(generated.text + HARNESS, encoding="utf-8")
        binary = base / "program"
        result = subprocess.run(
            ["rustc", "--edition", "2021", "--test", str(program), "-o", str(binary)],
            text=True,
            capture_output=True,
        )
        if result.returncode != 0:
            raise AssertionError(f"generated fixture does not compile:\n{result.stderr}\n---\n{generated.text}")
        run = subprocess.run([str(binary)], text=True, capture_output=True)
        if run.returncode != 0:
            raise AssertionError(f"generated fixture tests failed:\n{run.stdout}\n{run.stderr}")

    print("self-test: ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Extract implementor traits and wrappers from vendored Rust source.")
    sub = parser.add_subparsers(dest="command", required=True)

    report_parser = sub.add_parser("report", help="report what would be extracted from source files or directories")
    report_parser.add_argument("paths", nargs="+")
    report_parser.add_argument("--struct", dest="struct_name", help="only report one struct")
    report_parser.set_defaults(func=cmd_report)

    emit_parser = sub.add_parser("emit", help="emit the generated module for one source file")
    emit_parser.add_argument("file")
    emit_parser.add_argument("--struct", dest="struct_name", help="only emit one struct")
    emit_parser.add_argument("--out", help="write output here instead of stdout")
    emit_parser.set_defaults(func=cmd_emit)

    generate_parser = sub.add_parser("generate", help="generate the shim crate source trees from the vendored source")
    generate_parser.add_argument("--repo", help="repository root (default: this repository)")
    generate_parser.add_argument("--crate", choices=list(CRATE_SOURCES), help="generate only this crate (default: all)")
    generate_parser.add_argument("--out", help="output directory (requires --crate)")
    generate_parser.add_argument("--report", action="store_true", help="print skipped methods")
    generate_parser.set_defaults(func=cmd_generate)

    check_gen_parser = sub.add_parser("check-generated", help="verify the generated crate sources are up to date")
    check_gen_parser.add_argument("--repo", help="repository root (default: this repository)")
    check_gen_parser.add_argument("--crate", choices=list(CRATE_SOURCES), help="check only this crate (default: all)")
    check_gen_parser.add_argument("--out", help="output directory (requires --crate)")
    check_gen_parser.set_defaults(func=cmd_check_generated)

    override_parser = sub.add_parser("overrideable", help="list files with generic items (and update README)")
    override_parser.add_argument("paths", nargs="+")
    override_parser.add_argument("--readme", help="rewrite the managed Overrideable files block in this README")
    override_parser.set_defaults(func=cmd_overrideable)

    self_parser = sub.add_parser("self-test", help="run the script's own tests")
    self_parser.set_defaults(func=lambda _args: run_self_test())

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
