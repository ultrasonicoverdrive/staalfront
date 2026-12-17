#!/usr/bin/env python3
"""Pick the tests a change can break, from the tier table `scripts/test-tiers.tsv` (WP0.10).

Local runs test only what the change can break; CI still runs every test on every pull request
(Linux) and every join/main push (Linux and Windows). Standard library only: run with `python -I`.

    python -I scripts/pick_tests.py --check
        Every `test` target of every workspace package is in the table exactly once, every row
        names an existing target, the `gpu` tier and the `timing` flag match the sources, and
        every `.rs` file under a `tests/` directory belongs to a test target.
    python -I scripts/pick_tests.py [--base REF] [--also crate/target ...] [--run --slot a]
        Prints one `cargo test` line per crate, then every target it does NOT run (SKIPPED).
        `--run` runs those lines through `scripts/cargo-slot.sh`.

Which crates count as touched (T) by a changed path:
  - a path under a package directory: that package;
  - root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/**`: every package;
  - `assets/**`: every package whose Rust sources contain the string `assets` (printed);
  - `docs/**`, `*.md`, `.claude/**`, `.github/**`, `scripts/**`: no package, except a package
    whose sources outside `tests/` name a non-`.md` file by its last two path parts (outside
    comments), e.g. sf_look_preview names screenshots under docs/screenshots;
  - any other path: every package, with the warning "unmapped path".
R = the workspace packages that depend on T (normal, dev or build dependencies, transitively).
Selected: for T and R the lib tests, the bin tests and every `fast` target; for T the doc tests
(a separate command); any target whose own sources changed; any target whose sources name a
changed file outside the packages by its last two path parts (`docs/bench/README.md` is read by
sf_game `bench_scene` through `include_str!`); every `--also` target.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

TABLE = "scripts/test-tiers.tsv"
TIERS = ("fast", "long", "gpu")
FLAGS = ("-", "timing")
GPU_MARKERS = (
    "GpuOptions::software",
    "GpuOptions::test_hardware",
    "Renderer::headless",
    "Gpu::headless",
)
TIMING_MARKER = ".elapsed()"
ALL_PACKAGES_PATHS = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
NO_CRATE_PREFIXES = ("docs/", ".claude/", ".github/", "scripts/")

MOD_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", re.M)
LINE_COMMENT_RE = re.compile(r"(^|\s)//.*$", re.M)
PATH_ATTR_RE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*$')


# ---------------------------------------------------------------- workspace model


class Workspace:
    """The workspace from `cargo metadata --no-deps`, with paths relative to the root (posix)."""

    def __init__(self, metadata, root):
        self.root = root
        root_abs = os.path.abspath(metadata.get("workspace_root", root))
        names = {p["name"] for p in metadata["packages"]}
        self.packages = []  # in metadata order
        self.dir = {}
        self.deps = {}
        self.targets = {}  # package -> list of (kind, name, src relpath)
        for p in metadata["packages"]:
            name = p["name"]
            self.packages.append(name)
            self.dir[name] = _rel(os.path.dirname(p["manifest_path"]), root_abs)
            self.deps[name] = sorted(
                {d["name"] for d in p["dependencies"] if d["name"] in names and d["name"] != name}
            )
            ts = []
            for t in p["targets"]:
                kind = "+".join(t["kind"])
                ts.append((kind, t["name"], _rel(t["src_path"], root_abs)))
            self.targets[name] = ts

    def test_targets(self):
        """(package, target, src) of every integration-test target, in metadata order."""
        out = []
        for p in self.packages:
            for kind, name, src in self.targets[p]:
                if kind == "test":
                    out.append((p, name, src))
        return out

    def has_kind(self, package, kind):
        return any(k == kind or kind in k.split("+") for k, _, _ in self.targets[package])

    def package_of(self, path):
        best = None
        for p in self.packages:
            d = self.dir[p]
            if d and (path == d or path.startswith(d + "/")):
                if best is None or len(d) > len(self.dir[best]):
                    best = p
        return best

    def reverse_deps(self, touched):
        out = set()
        changed = True
        while changed:
            changed = False
            for p in self.packages:
                if p in touched or p in out:
                    continue
                if any(d in touched or d in out for d in self.deps[p]):
                    out.add(p)
                    changed = True
        return out

    def read(self, rel):
        try:
            with open(os.path.join(self.root, rel), encoding="utf-8", errors="replace") as f:
                return f.read()
        except OSError:
            return None

    def sources(self, src):
        """The target's root file and every file it reaches through `mod x;` lines."""
        seen = []
        todo = [(src, True)]
        while todo:
            rel, is_root = todo.pop()
            if rel in seen:
                continue
            text = self.read(rel)
            if text is None:
                continue
            seen.append(rel)
            base = os.path.basename(rel)
            here = os.path.dirname(rel)
            if is_root or base in ("mod.rs", "lib.rs", "main.rs"):
                child_dir = here
            else:
                child_dir = posix_join(here, base[: -len(".rs")])
            lines = text.splitlines()
            for i, line in enumerate(lines):
                m = MOD_RE.match(line)
                if not m:
                    continue
                attr = PATH_ATTR_RE.search(lines[i - 1]) if i > 0 else None
                if attr:
                    todo.append((posix_norm(posix_join(here, attr.group(1))), False))
                    continue
                for cand in (
                    posix_join(child_dir, m.group(1) + ".rs"),
                    posix_join(child_dir, m.group(1), "mod.rs"),
                ):
                    if self.read(cand) is not None:
                        todo.append((cand, False))
                        break
        return sorted(seen)

    def package_rs_files(self, package):
        out = []
        top = os.path.join(self.root, self.dir[package])
        for dirpath, dirnames, filenames in os.walk(top):
            dirnames[:] = [d for d in dirnames if d not in ("target", ".git")]
            for f in filenames:
                if f.endswith(".rs"):
                    out.append(_rel(os.path.join(dirpath, f), self.root))
        return sorted(out)


def _rel(path, root):
    return os.path.relpath(os.path.abspath(path), os.path.abspath(root)).replace(os.sep, "/")


def posix_join(*parts):
    return "/".join(p for p in parts if p)


def posix_norm(path):
    out = []
    for part in path.split("/"):
        if part == "..":
            if out:
                out.pop()
        elif part not in ("", "."):
            out.append(part)
    return "/".join(out)


def load_metadata(root):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=root,
        check=True,
        capture_output=True,
    ).stdout
    return json.loads(out)


# ---------------------------------------------------------------- the table


def parse_table(text):
    """Rows (crate, target, tier, flags, line number) and the format errors."""
    rows, errors = [], []
    header_seen = False
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.rstrip("\r")
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        cols = line.split("\t")
        if not header_seen:
            header_seen = True
            if cols != ["crate", "target", "tier", "flags"]:
                errors.append(f"line {n}: header must be 'crate<TAB>target<TAB>tier<TAB>flags'")
            continue
        if len(cols) != 4:
            errors.append(f"line {n}: expected 4 tab-separated columns, got {len(cols)}")
            continue
        crate, target, tier, flags = cols
        if tier not in TIERS:
            errors.append(f"line {n}: {crate}/{target}: tier '{tier}' is not one of {TIERS}")
        if flags not in FLAGS:
            errors.append(f"line {n}: {crate}/{target}: flags '{flags}' is not one of {FLAGS}")
        rows.append((crate, target, tier, flags, n))
    if not header_seen:
        errors.append("the table has no header line")
    return rows, errors


def target_facts(ws, src):
    text = "".join(ws.read(f) or "" for f in ws.sources(src))
    gpu = any(m in text for m in GPU_MARKERS)
    timing = TIMING_MARKER in text
    return gpu, timing


def check(ws, table_text):
    """The list of offences; empty when the table and the workspace agree."""
    rows, errors = parse_table(table_text)
    out = list(errors)
    actual = {(p, t): src for p, t, src in ws.test_targets()}
    seen = {}
    for crate, target, tier, flags, n in rows:
        key = (crate, target)
        if key in seen:
            out.append(f"line {n}: {crate}/{target} is listed twice (also line {seen[key]})")
            continue
        seen[key] = n
        if key not in actual:
            out.append(f"line {n}: {crate}/{target} is not a test target of the workspace")
            continue
        gpu, timing = target_facts(ws, actual[key])
        if gpu and tier != "gpu":
            out.append(f"line {n}: {crate}/{target} uses the GPU but is tier '{tier}' (want gpu)")
        if not gpu and tier == "gpu":
            out.append(f"line {n}: {crate}/{target} is tier gpu but its sources name no GPU marker")
        if timing and flags != "timing":
            out.append(f"line {n}: {crate}/{target} calls .elapsed() but has no 'timing' flag")
        if not timing and flags == "timing":
            out.append(f"line {n}: {crate}/{target} has the 'timing' flag but no .elapsed()")
    for key, src in actual.items():
        if key not in seen:
            gpu, timing = target_facts(ws, src)
            row = "\t".join([key[0], key[1], "gpu" if gpu else "fast", "timing" if timing else "-"])
            out.append(f"missing row for {key[0]}/{key[1]} ({src}); suggested: {row}")
    out.extend(unreachable_test_files(ws))
    return out


def unreachable_test_files(ws):
    """`.rs` files under a package's `tests/` that no test target reaches: they would never run."""
    out = []
    for p in ws.packages:
        reached = set()
        for kind, _, src in ws.targets[p]:
            if kind == "test":
                reached.update(ws.sources(src))
        tests_dir = posix_join(ws.dir[p], "tests") + "/"
        for f in ws.package_rs_files(p):
            if f.startswith(tests_dir) and f not in reached:
                out.append(f"{f} is under tests/ but no test target of {p} reaches it")
    return out


# ---------------------------------------------------------------- selection


def assets_packages(ws):
    out = []
    for p in ws.packages:
        for f in ws.package_rs_files(p):
            if "assets" in (ws.read(f) or ""):
                out.append(p)
                break
    return out


def packages_naming(ws, path):
    """Packages whose sources outside `tests/` name the file by its last two path parts."""
    key = "/".join(path.split("/")[-2:])
    out = []
    for p in ws.packages:
        tests_dir = posix_join(ws.dir[p], "tests") + "/"
        for f in ws.package_rs_files(p):
            if not f.startswith(tests_dir) and key in strip_comments(ws.read(f) or ""):
                out.append(p)
                break
    return out


def touched_packages(ws, paths):
    """(T, notes, warnings) for the changed paths."""
    touched, notes, warnings = set(), [], []
    assets_users = None
    for path in paths:
        path = path.replace("\\", "/")
        p = ws.package_of(path)
        if p:
            touched.add(p)
        elif path in ALL_PACKAGES_PATHS or path.startswith(".cargo/"):
            touched.update(ws.packages)
            notes.append(f"{path}: build setup, every package")
        elif path.startswith("assets/"):
            if assets_users is None:
                assets_users = assets_packages(ws)
                notes.append("assets/ changed: packages whose sources name 'assets': " + ", ".join(assets_users))
            touched.update(assets_users)
        elif path.endswith(".md") or path.startswith(NO_CRATE_PREFIXES):
            # A `.md` file is named in many assert messages and comments ("measured in
            # docs/rules/x.md") but read by no library; a test that reads one is found per target.
            for q in [] if path.endswith(".md") else packages_naming(ws, path):
                touched.add(q)
                notes.append(f"{path}: named in the non-test sources of {q}")
        else:
            touched.update(ws.packages)
            warnings.append(f"unmapped path {path}: every package")
    return touched, notes, warnings


def select(ws, rows, paths, also=()):
    """The plan: per package the cargo arguments, plus the skipped targets and the notes."""
    tier = {(c, t): (tr, fl) for c, t, tr, fl, _ in rows}
    touched, notes, warnings = touched_packages(ws, paths)
    rdeps = ws.reverse_deps(touched)
    changed = {p.replace("\\", "/") for p in paths}
    also = set(also)
    known = {(p, t) for p, t, _ in ws.test_targets()}
    for a in sorted(also):
        if a not in known:
            raise SystemExit(f"--also {a[0]}/{a[1]}: no such test target")
    outside = [p for p in changed if ws.package_of(p) is None]
    chosen = set()
    reasons = {}
    for p, t, src in ws.test_targets():
        tr = tier.get((p, t), ("fast", "-"))[0]
        why = None
        if (p, t) in also:
            why = "--also"
        elif any(f in changed for f in ws.sources(src)):
            why = "its sources changed"
        elif names_changed_file(ws, src, outside):
            why = "it names a changed file"
        elif tr == "fast" and (p in touched or p in rdeps):
            why = "fast"
        if why:
            chosen.add((p, t))
            reasons[(p, t)] = why
    commands = []
    for p in ws.packages:
        args = []
        if p in touched or p in rdeps:
            if ws.has_kind(p, "lib"):
                args.append("--lib")
            if any(k == "bin" for k, _, _ in ws.targets[p]):
                args.append("--bins")
        for kind, t, _ in ws.targets[p]:
            if kind == "test" and (p, t) in chosen:
                args += ["--test", t]
        if args:
            commands.append((p, args))
        if p in touched and ws.has_kind(p, "lib"):
            commands.append((p, ["--doc"]))
    skipped = [(p, t, tier.get((p, t), ("fast", "-"))[0]) for p, t, _ in ws.test_targets() if (p, t) not in chosen]
    return {
        "touched": sorted(touched, key=ws.packages.index),
        "rdeps": sorted(rdeps, key=ws.packages.index),
        "commands": commands,
        "selected": sorted(chosen),
        "reasons": reasons,
        "skipped": skipped,
        "total": len(known),
        "notes": notes,
        "warnings": warnings,
    }


def names_changed_file(ws, src, outside):
    """True when the target's sources name a changed file outside the packages, by its last two
    path parts (e.g. `include_str!("../../../docs/bench/README.md")` names `bench/README.md`)."""
    if not outside:
        return False
    text = "\n".join(strip_comments(ws.read(f) or "") for f in ws.sources(src))
    return any("/".join(p.split("/")[-2:]) in text for p in outside)


def strip_comments(text):
    """Rust source without `//` line comments (a doc file named in a comment is not read)."""
    return LINE_COMMENT_RE.sub("", text)


def cargo_line(package, args, jobs, configs=()):
    cfg = [x for c in configs for x in ("--config", c)]
    return ["cargo", "test"] + cfg + ["--no-fail-fast", "-j", str(jobs), "-p", package] + args


def changed_paths(root, base):
    def git(*a):
        return subprocess.run(["git", *a], cwd=root, check=True, capture_output=True, text=True).stdout

    mb = git("merge-base", "HEAD", base).strip()
    paths = set(git("diff", "--name-only", mb).split())
    paths.update(git("diff", "--name-only", "HEAD").split())
    paths.update(git("ls-files", "-o", "--exclude-standard").split())
    return sorted(paths)


def find_bash():
    if os.environ.get("SF_BASH"):
        return os.environ["SF_BASH"]
    if os.name == "nt":
        # Not C:\Windows\System32\bash.exe (WSL): the Git for Windows bash next to git.
        git = shutil.which("git")
        if git:
            top = os.path.dirname(os.path.dirname(git))
            cand = os.path.join(top, "bin", "bash.exe")
            if os.path.exists(cand):
                return cand
    return "bash"


def print_plan(plan, jobs, out=None, configs=()):
    out = out or sys.stdout
    w = lambda s="": print(s, file=out)  # noqa: E731
    for n in plan["notes"]:
        w(f"note: {n}")
    for n in plan["warnings"]:
        w(f"WARNING: {n}")
    w("touched crates: " + (", ".join(plan["touched"]) or "none"))
    w("crates that depend on them: " + (", ".join(plan["rdeps"]) or "none"))
    if not plan["commands"]:
        w("no Rust change: nothing to test")
    else:
        w("RUN:")
        for p, args in plan["commands"]:
            w("  " + " ".join(cargo_line(p, args, jobs, configs)))
        for p, t in plan["selected"]:
            if plan["reasons"][(p, t)] != "fast":
                w(f"  ({p}/{t}: {plan['reasons'][(p, t)]})")
    w("SKIPPED (CI runs them):")
    for p, t, tr in plan["skipped"]:
        w(f"  {p}/{t}\t{tr}")
    w(f"selected {len(plan['selected'])} of {plan['total']} targets")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="check the table against the workspace")
    ap.add_argument("--base", default="origin/join/look-v2", help="the PR's base branch")
    ap.add_argument("--also", action="append", default=[], metavar="CRATE/TARGET")
    ap.add_argument("--paths", nargs="*", help="use these changed paths instead of git")
    ap.add_argument("--run", action="store_true", help="run the commands through scripts/cargo-slot.sh")
    ap.add_argument("--slot", default=os.environ.get("SF_SLOT", "a"), help="cargo-slot.sh slot (a or b)")
    ap.add_argument("-j", "--jobs", type=int, default=2)
    ap.add_argument("--config", action="append", default=[], help="passed to cargo as --config (repeatable); not needed since WP0.11, the dev profile is in Cargo.toml")
    ap.add_argument("--metadata", help="read cargo metadata JSON from this file (tests)")
    ap.add_argument("--root", default=None)
    a = ap.parse_args(argv)
    root = a.root or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    if a.metadata:
        with open(a.metadata, encoding="utf-8") as f:
            meta = json.load(f)
    else:
        meta = load_metadata(root)
    ws = Workspace(meta, root)
    table_text = ws.read(TABLE)
    if table_text is None:
        print(f"{TABLE} not found", file=sys.stderr)
        return 1
    if a.check:
        offences = check(ws, table_text)
        n = len(ws.test_targets())
        if offences:
            print(f"{TABLE}: {len(offences)} problem(s):")
            for o in offences:
                print("  " + o)
            return 1
        print(f"{TABLE}: ok, {n} test targets, each listed once")
        return 0
    rows, errors = parse_table(table_text)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    also = []
    for s in a.also:
        if "/" not in s:
            raise SystemExit(f"--also {s}: expected CRATE/TARGET")
        also.append(tuple(s.split("/", 1)))
    paths = a.paths if a.paths is not None else changed_paths(root, a.base)
    plan = select(ws, rows, paths, also)
    print_plan(plan, a.jobs, configs=a.config)
    if not a.run or not plan["commands"]:
        return 0
    bash = find_bash()
    slot = os.path.join(root, "scripts", "cargo-slot.sh")
    failed = []
    for p, args in plan["commands"]:
        cmd = [bash, slot, a.slot] + cargo_line(p, args, a.jobs, a.config)[1:]
        print("+ scripts/cargo-slot.sh " + " ".join(cmd[2:]), flush=True)
        if subprocess.run(cmd, cwd=root).returncode != 0:
            failed.append(" ".join(cargo_line(p, args, a.jobs, a.config)))
    print_plan(plan, a.jobs, configs=a.config)
    if failed:
        print("FAILED:")
        for f in failed:
            print("  " + f)
        return 1
    print("all selected tests passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
