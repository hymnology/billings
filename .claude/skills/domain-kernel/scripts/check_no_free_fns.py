#!/usr/bin/env python3
"""No-free-functions convention guard (EPIC-13).

Lists every module-level `fn` in Rust sources: a `fn` item that is not inside
an `impl` block, a `trait`, or another `fn` body. A `fn` inside a nested `mod`
still counts — the module is not a type.

Allowed, so never reported:
- `fn main`, at the top level of a binary root (`main.rs`, `build.rs`, or a
  file under `bin/`, `examples/` or `benches/`).
- `#[test]`, `#[<path>::test(…)]`, `#[rstest]` and `#[test_case(…)]`
  functions — the harness needs them free.
- `serialize` / `deserialize` inside a nested `mod` (a serde `with = "…"` module).
- `#[deprecated]` wrappers kept for one release after a function moves.
- Anything inside a `macro_rules!` body or an `extern { … }` block.

Helpers inside `#[cfg(test)]` modules, and under `tests/` or `benches/`, are
reported as TEST findings. They do not fail `--enforce`; they do fail
`--strict`.

Heuristic by design — a tokenizer, not a compiler. It skips comments, strings,
raw strings and char literals, and tracks brace nesting.

Usage:
    python3 check_no_free_fns.py [--enforce | --strict] <crate-or-file> [...]

Exit code: 0 in report mode. With --enforce, 1 if any non-test finding.
With --strict, 1 if any finding. 2 on bad usage.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path

SKIP_DIRS = {"target", ".git", "node_modules", "vendor"}
TEST_DIRS = {"tests", "benches"}
TEST_ATTR = re.compile(r"^(?:\w+::)*(?:test|rstest|test_case)(?:\(.*\))?$")
CFG_TEST_ATTR = re.compile(r"^cfg\(.*\btest\b")
MAIN_FILES = {"main.rs", "build.rs"}
MAIN_DIRS = {"bin", "examples", "benches"}
SERDE_WITH_FNS = {"serialize", "deserialize"}
# Frames in which a `fn` item is not module-level.
HOSTING = {"impl", "trait", "fn", "opaque"}


@dataclass(frozen=True)
class Finding:
    path: Path
    line: int
    name: str
    in_test: bool


@dataclass
class Tok:
    kind: str  # "ident" | "punct" | "lit"
    text: str
    line: int


def tokenize(src: str) -> list[Tok]:
    toks: list[Tok] = []
    i, n, line = 0, len(src), 1
    while i < n:
        c = src[i]
        if c == "\n":
            line += 1
            i += 1
        elif c.isspace():
            i += 1
        elif src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
        elif src.startswith("/*", i):
            depth, i = 1, i + 2
            while i < n and depth:
                if src.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif src.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    line += src[i] == "\n"
                    i += 1
        elif m := re.compile(r'b?r(#*)"').match(src, i):
            close = '"' + m.group(1)
            j = src.find(close, m.end())
            j = n if j < 0 else j + len(close)
            line += src.count("\n", i, j)
            toks.append(Tok("lit", "", line))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            line += src.count("\n", i, j)
            toks.append(Tok("lit", "", line))
            i = j + 1
        elif c == "'":
            if i + 1 < n and src[i + 1] == "\\":
                j = src.find("'", i + 2)
                i = n if j < 0 else j + 1
                toks.append(Tok("lit", "", line))
            elif i + 2 < n and src[i + 2] == "'":
                toks.append(Tok("lit", "", line))
                i += 3
            else:  # lifetime
                j = i + 1
                while j < n and (src[j].isalnum() or src[j] == "_"):
                    j += 1
                i = j
        elif c.isalpha() or c == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            toks.append(Tok("ident", src[i:j], line))
            i = j
        else:
            toks.append(Tok("punct", c, line))
            i += 1
    return toks


def is_test_path(path: Path) -> bool:
    return any(part in TEST_DIRS for part in path.parts)


def is_cfg_test(attr: str) -> bool:
    """`cfg(test)` or `cfg(any(test, …))`, but not `cfg(not(test))`."""
    return bool(CFG_TEST_ATTR.match(attr)) and "not(" not in attr


def is_binary_root(path: Path) -> bool:
    """A file whose top-level `fn main` is a program entry point."""
    return path.name in MAIN_FILES or bool(MAIN_DIRS.intersection(path.parts))


def scan_source(src: str, path: Path) -> list[Finding]:
    toks = tokenize(src)
    findings: list[Finding] = []
    stack: list[str] = []  # frame kinds: mod, test_mod, impl, trait, fn, opaque, other
    header: list[Tok] = []  # tokens of the current item header, attributes excluded
    attrs: list[str] = []  # attributes on the current item header
    file_test = is_test_path(path)
    i, n = 0, len(toks)

    nest = 0  # `[`/`(` depth inside the current header: `[u8; 4]` is not an item end

    def reset() -> None:
        nonlocal nest
        header.clear()
        attrs.clear()
        nest = 0

    while i < n:
        t = toks[i]
        # Attribute: `#[...]` or `#![...]`.
        if t.text == "#" and i + 1 < n and toks[i + 1].text in ("[", "!"):
            inner = toks[i + 1].text == "!"
            j = i + (2 if inner else 1)
            if j < n and toks[j].text == "[":
                depth, k = 0, j
                while k < n:
                    depth += {"[": 1, "]": -1}.get(toks[k].text, 0)
                    if depth == 0:
                        break
                    k += 1
                text = "".join(x.text for x in toks[j + 1 : k])
                if inner:
                    if not stack and is_cfg_test(text):
                        file_test = True
                else:
                    attrs.append(text)
                i = k + 1
                continue
        if t.text == "{":
            stack.append(frame_kind(header, attrs, stack))
            reset()
        elif t.text == "}":
            if stack:
                stack.pop()
            reset()
        elif t.text == ";" and nest == 0:
            reset()
        else:
            if t.text in "[(":
                nest += 1
            elif t.text in "])" and nest:
                nest -= 1
            if (
                t.text == "fn"
                and i + 1 < n
                and toks[i + 1].kind == "ident"
                and not HOSTING.intersection(stack)
            ):
                name = toks[i + 1].text
                in_test = file_test or "test_mod" in stack
                exempt = (
                    any(TEST_ATTR.match(a) for a in attrs)
                    or any(a.startswith("deprecated") for a in attrs)
                    or (name == "main" and not stack and is_binary_root(path))
                    or (
                        name in SERDE_WITH_FNS
                        and any(s in ("mod", "test_mod") for s in stack)
                    )
                )
                if not exempt:
                    findings.append(Finding(path, toks[i + 1].line, name, in_test))
            header.append(t)
        i += 1
    return findings


def frame_kind(header: list[Tok], attrs: list[str], stack: list[str]) -> str:
    if HOSTING.intersection(stack):
        return "other"
    words = [t.text for t in header if t.kind == "ident"]
    texts = [t.text for t in header]
    if "macro_rules" in words:
        return "opaque"
    for k, t in enumerate(header[:-1]):
        if t.text == "fn" and header[k + 1].kind == "ident":
            return "fn"
    if "impl" in words:
        return "impl"
    if "trait" in words:
        return "trait"
    if "mod" in words:
        if "test_mod" in stack or any(is_cfg_test(a) for a in attrs):
            return "test_mod"
        return "mod"
    if "extern" in words and texts[-1:] != ["="]:
        return "opaque"
    return "other"


def rust_files(root: Path) -> list[Path]:
    if root.is_file():
        return [root]
    return sorted(
        p for p in root.rglob("*.rs") if not SKIP_DIRS.intersection(p.parts)
    )


def main() -> None:
    args = sys.argv[1:]
    mode = "report"
    if args and args[0] in ("--enforce", "--strict"):
        mode = args.pop(0)[2:]
    if not args:
        print(__doc__.strip().split("Usage:")[1].split("Exit")[0].strip())
        sys.exit(2)
    findings: list[Finding] = []
    for arg in args:
        root = Path(arg)
        if not root.exists():
            print(f"no such path: {root}", file=sys.stderr)
            sys.exit(2)
        for f in rust_files(root):
            findings.extend(scan_source(f.read_text(encoding="utf-8", errors="replace"), f))

    code = [f for f in findings if not f.in_test]
    test = [f for f in findings if f.in_test]
    for label, group in (("FREE", code), ("TEST", test)):
        for f in group:
            print(f"{label}  {f.path}:{f.line}  fn {f.name}")
    print(f"\nmodule-level fns: {len(code)} in code, {len(test)} in test code")

    failing = {"report": [], "enforce": code, "strict": findings}[mode]
    sys.exit(1 if failing else 0)


if __name__ == "__main__":
    main()
