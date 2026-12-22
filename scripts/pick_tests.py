#!/usr/bin/env python3
"""Pick the tests a change can break, from the tier table `scripts/test-tiers.tsv` (WP0.10).

Local runs test only what the change can break; CI still runs every test on every pull request
(Linux) and every join/main push (Linux and Windows). Standard library only: run with `python -I`.

    python -I scripts/pick_tests.py --check
        Every `test` target of every workspace package is in the table exactly once, every row
        names an existing target, the `gpu` tier and the `timing` flag match the sources, and
        every `.rs` file under a `tests/` directory belongs to a test target.
    python -I scripts/pick_tests.py [--base REF] [--also crate/target ...] [--budget MIN] [--run --slot a]
        Prints one `cargo test` line per crate, then every target it does NOT run (SKIPPED).
        `--run` runs those lines in the slot's target directory, sharing `slot_guard` from
        `scripts/cargo_slot.py` (cargo is started from Python, never through bash, so `--config`
        values with quotes reach cargo intact on Windows).

Test programs (WP0.12): a test target whose root declares modules with `#[test]` functions
(e.g. sf_game `tests/gpu/main.rs`) is a program; each such module is a unit with its own table
row `<program>::<module>`, and the other modules are helpers shared by the program. Everything
below that says "target" works per unit: a changed module selects that module only (run as
`--test <program> -- <module>::`), a changed helper or main.rs selects the whole program, and
`--also crate/<module>` (the old target name), `crate/<program>::<module>` or `crate/<program>`
all work. --check also fails when one program mixes tiers or holds a `timing` module, and when
the root of a program (its `main.rs`) holds a `#[test]` itself (WP0.13: such a test is in no unit,
so no row, tier or timing check covers it). A `mod x;` line inside a block comment or under
`#[cfg(any())]` (compiled out) does not reach `x`.

Which crates count as touched (T) by a changed path:
  - a path under a package directory: that package;
  - root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/**`: every package;
  - `assets/**`: selectively routed — `assets/shaders/` to packages whose non-test sources name the shader file (else `sf_render`), `assets/terrain/` to `sf_render` and `sf_terrain_gen`, `assets/scenarios/` to `sf_headless` (plus `sf_data` for `*/match.ron`), `assets/audio/` by subdir (`sfx/` -> `sf_audio`, `sf_game`, `sf_sound_gen`; `music/` -> `sf_audio`, `sf_game`, `sf_music_gen`; `voice/briefing/` -> `sf_audio`, `sf_game`, `sf_cutscene`; `voice/` -> `sf_audio`, `sf_game`, `sf_voice_gen`; other -> `sf_audio`, `sf_game`, `sf_music_gen`), and `assets/config/` to the union of packages whose non-test sources name the file by last two path parts or basename; any other `assets/` path (or unmatched `assets/config/` file) falls back to every package whose Rust sources contain the string `assets` (printed);
  - `content/**`: every package whose Rust sources (tests included) contain `content/` (printed);
  - a non-`.rs` file inside a package: that package, plus every package whose sources outside
    `tests/` name it by its last two path parts;
  - `docs/**`, `*.md`, `.claude/**`, `.github/**`, `scripts/**`: no package, except a package
    whose sources outside `tests/` name a non-`.md` file by its last two path parts (outside
    comments), e.g. sf_look_preview names screenshots under docs/screenshots;
  - any other path: every package, with the warning "unmapped path".
R = the workspace packages that depend on T (normal, dev or build dependencies, transitively).
Selected: for T and R the lib tests, the bin tests and every `fast` target; for T the doc tests
(a separate command); any target whose own sources changed; any target whose sources name a
changed non-`.rs` file by its last two path parts (`docs/bench/README.md` is read by sf_game
`bench_scene` through `include_str!`), or, for a file under `content/` or inside a package, name
its directory by its last two parts (`format!("content/missions/{m}.md")`, `tests/golden`);
every `scan-tests` target when a `.rs` file under a `tests/` directory changed; the `pin`
targets of a generator whose sources or generated assets (`assets/set_vN/`) changed; every
`--also` target. When render inputs changed and `gpu`/`look` targets are skipped, a WARNING.

Budget (WP0.114): `--budget MINUTES` (default 15, 0 = no limit) leaves the tests that cost the most
for the least to CI. The estimate of a unit is its seconds on CI in `scripts/test-costs.tsv` (the
slower of Linux and Windows; 5 s without a row) plus 4 s to link each program. Only the lib, bin
and `fast` tests of crates that merely DEPEND on a touched crate can be cut: nearest dependent
first, cheapest first, whatever still fits is kept. Never cut: everything of a touched crate, a
`judge` unit, the lib tests of sf_sim (`JUDGE_LIBS`), and every unit selected for another reason than `fast` (`--also`, own sources, a
file it names, `scan-tests`, `pin`). What was cut is printed as `SKIPPED (over budget, CI runs
them)`: paste that block in the PR body, a break in it shows in the PR's CI run.

Table flags (column `flags`, comma separated, or `-`):
  timing      the sources call `.elapsed()` (checked);
  cpu         CPU only although its sources name a GPU marker (e.g. in a doc comment): exempt
              from the marker check, never tier gpu; needs a `why`;
  scan-tests  reads the sources of every `tests/` directory: selected when any of them changes;
  pin         "committed file equals a fresh generator run": selected when its generator or a
              generated asset family it names changes, whatever its tier;
  look        CPU test of the look (counted in the render-inputs warning with the gpu tier);
  judge       pins the determinism of the sim: never cut by --budget; a `fast` row only.
Column `why`: required (not `-`) for a `long` row and for a `cpu` flag.
"""

import argparse
import json
import os
import re
import subprocess
import sys

_SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
if _SCRIPTS_DIR not in sys.path:
    sys.path.insert(0, _SCRIPTS_DIR)
from cargo_slot import assets_env, git_out, posix_join, slot_guard  # noqa: E402

TABLE = "scripts/test-tiers.tsv"
TIERS = ("fast", "long", "gpu")
FLAGS = ("timing", "cpu", "scan-tests", "pin", "look", "judge")
HEADER = ["crate", "target", "tier", "flags", "why"]
COSTS = "scripts/test-costs.tsv"
COSTS_HEADER = ["crate", "unit", "linux_s", "windows_s"]
DEFAULT_BUDGET = 15.0  # minutes
UNIT_SECONDS = 5.0  # a unit without a row in COSTS
# Crates whose lib tests are never cut when the crate or one of its dependencies is touched; the
# `judge` flag of the table does the same for test targets, but a lib has no row there.
JUDGE_LIBS = ("sf_sim",)
LINK_SECONDS = 4.0  # per test program; an estimate, not a measurement
GPU_MARKERS = (
    "GpuOptions::software",
    "GpuOptions::test_hardware",
    "Renderer::headless",
    "Gpu::headless",
)
TIMING_MARKER = ".elapsed()"
ALL_PACKAGES_PATHS = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
NO_CRATE_PREFIXES = ("docs/", ".claude/", ".github/", "scripts/")
# Paths whose change can move a rendered picture (D6 of the #251 sweep).
RENDER_PREFIXES = (
    "assets/shaders/",
    "crates/sf_render/src/",
    "crates/sf_ui/src/",
    "crates/sf_game/src/",
    "assets/fx/",
    "assets/terrain/",
    "assets/set_v",
    "crates/sf_cutscene/src/",
    "tools/sf_model_gen/src/",
    "assets/icons/",
    "assets/fonts/",
    "assets/ui/",
)
# Words in an `assets/config/` file name that mark it as presentation data.
RENDER_CONFIG_WORDS = ("_look", "paint", "palette")
GENERATED_RE = re.compile(r"^assets/(set_v\d+)/")

# A `mod name;` line; group 1 holds attributes written on the same line before it.
MOD_RE = re.compile(
    r"^\s*((?:#\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", re.M
)
LINE_COMMENT_RE = re.compile(r"(^|\s)//.*$", re.M)
PATH_ATTR_RE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
# `#[cfg(any())]`: an empty `any` is false, so the item is compiled out.
CFG_OFF_RE = re.compile(r"#\[cfg\(\s*any\(\s*\)\s*\)\]")
TEST_ATTR_RE = re.compile(r"#\[test\]")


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
        self._units = None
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

    def child_mods(self, rel, is_root):
        """`(name, file)` of every `mod name;` line of the file `rel` whose file exists. A line
        inside a block comment, or with `#[cfg(any())]` on it or on the attribute lines right
        above it, is not a module (compiled out)."""
        text = self.read(rel)
        if text is None:
            return []
        base = os.path.basename(rel)
        here = os.path.dirname(rel)
        if is_root or base in ("mod.rs", "lib.rs", "main.rs"):
            child_dir = here
        else:
            child_dir = posix_join(here, base[: -len(".rs")])
        out = []
        lines = strip_block_comments(text).splitlines()
        for i, line in enumerate(lines):
            m = MOD_RE.match(line)
            if not m:
                continue
            name = m.group(2)
            attrs = [m.group(1)]
            j = i - 1
            while j >= 0 and lines[j].strip().startswith("#["):
                attrs.append(lines[j])
                j -= 1
            attr_text = "\n".join(attrs)
            if CFG_OFF_RE.search(attr_text):
                continue
            attr = PATH_ATTR_RE.search(attr_text)
            if attr:
                out.append((name, posix_norm(posix_join(here, attr.group(1)))))
                continue
            for cand in (
                posix_join(child_dir, name + ".rs"),
                posix_join(child_dir, name, "mod.rs"),
            ):
                if self.read(cand) is not None:
                    out.append((name, cand))
                    break
        return out

    def sources(self, src, is_root=True):
        """The file `src` and every file it reaches through `mod x;` lines (`src` is a crate root
        unless `is_root` is false, e.g. a module of a test program)."""
        seen = []
        todo = [(src, is_root)]
        while todo:
            rel, root = todo.pop()
            if rel in seen or self.read(rel) is None:
                continue
            seen.append(rel)
            todo.extend((cand, False) for _, cand in self.child_mods(rel, root))
        return sorted(seen)

    def units(self):
        """The test units, in metadata order: `(package, name, files, target)`.

        A test target whose root declares modules with `#[test]` functions is a test program
        (WP0.12): each such module is a unit named `<target>::<module>`, with the files that
        module reaches plus the program's helpers. Its other modules are helpers shared by the program. Any other test target
        is one unit named like the target, with all its files."""
        if self._units is None:
            self._units = []
            for p, t, src in self.test_targets():
                mods, helpers = [], []
                for name, f in self.child_mods(src, True):
                    files = self.sources(f, False)
                    if any(TEST_ATTR_RE.search(self.read(x) or "") for x in files):
                        mods.append((name, files))
                    else:
                        helpers.extend(files)
                if not mods:
                    self._units.append((p, t, self.sources(src), t))
                for name, files in mods:
                    # A module's tests may call the program's helpers (`crate::fixtures`).
                    self._units.append((p, f"{t}::{name}", sorted(set(files) | set(helpers)), t))
        return self._units

    def program_files(self, package, target):
        """Every file of a test target (the root, its helpers and its modules)."""
        for p, t, src in self.test_targets():
            if (p, t) == (package, target):
                return self.sources(src)
        return []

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
    """Rows (crate, target, tier, flags, why, line number) and the format errors; `flags` is a
    tuple (empty for `-`)."""
    rows, errors = [], []
    header_seen = False
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.rstrip("\r")
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        cols = line.split("\t")
        if not header_seen:
            header_seen = True
            if cols != HEADER:
                errors.append(f"line {n}: header must be '" + "<TAB>".join(HEADER) + "'")
            continue
        if len(cols) != len(HEADER):
            errors.append(f"line {n}: expected {len(HEADER)} tab-separated columns, got {len(cols)}")
            continue
        crate, target, tier, flag_text, why = cols
        flags = () if flag_text == "-" else tuple(flag_text.split(","))
        if tier not in TIERS:
            errors.append(f"line {n}: {crate}/{target}: tier '{tier}' is not one of {TIERS}")
        for f in flags:
            if f not in FLAGS:
                errors.append(f"line {n}: {crate}/{target}: flag '{f}' is not one of {FLAGS}")
        if tier == "long" and why.strip() in ("", "-"):
            errors.append(f"line {n}: {crate}/{target}: a long row needs a reason in column 'why'")
        if "cpu" in flags and why.strip() in ("", "-"):
            errors.append(f"line {n}: {crate}/{target}: the 'cpu' flag needs a reason in column 'why'")
        if "cpu" in flags and tier == "gpu":
            errors.append(f"line {n}: {crate}/{target}: the 'cpu' flag cannot be tier gpu")
        if "judge" in flags and tier != "fast":
            errors.append(f"line {n}: {crate}/{target}: the 'judge' flag needs tier fast (the picker selects no other tier by itself)")
        rows.append((crate, target, tier, flags, why, n))
    if not header_seen:
        errors.append("the table has no header line")
    return rows, errors


def parse_costs(text):
    """`(crate, unit) -> seconds` (the slower system) and the format errors."""
    out, errors, header_seen = {}, [], False
    for n, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        cols = line.split("\t")
        if not header_seen:
            header_seen = True
            if cols != COSTS_HEADER:
                errors.append(f"{COSTS} line {n}: header must be '" + "<TAB>".join(COSTS_HEADER) + "'")
            continue
        try:
            crate, unit, linux, windows = cols
            out[(crate, unit)] = max(float(s) for s in (linux, windows) if s != "-")
        except ValueError:
            errors.append(f"{COSTS} line {n}: expected crate, unit and two numbers (one may be '-')")
    return out, errors


def target_facts(ws, files):
    text = "".join(ws.read(f) or "" for f in files)
    gpu = any(m in text for m in GPU_MARKERS)
    timing = TIMING_MARKER in text
    return gpu, timing


def check(ws, table_text):
    """The list of offences; empty when the table and the workspace agree."""
    rows, errors = parse_table(table_text)
    out = list(errors)
    actual = {(p, u): files for p, u, files, _ in ws.units()}
    program = {(p, u): t for p, u, _, t in ws.units() if u != t}
    programs = {(p, t) for (p, _), t in program.items()}
    seen = {}
    for crate, target, tier, flags, _why, n in rows:
        key = (crate, target)
        if key in seen:
            out.append(f"line {n}: {crate}/{target} is listed twice (also line {seen[key]})")
            continue
        seen[key] = n
        if key in programs:
            out.append(
                f"line {n}: {crate}/{target} is a test program: list each of its modules as "
                f"{target}::<module> instead"
            )
            continue
        if key not in actual:
            out.append(f"line {n}: {crate}/{target} is not a test target of the workspace")
            continue
        if key in program and "timing" in flags:
            out.append(
                f"line {n}: {crate}/{target} asserts on wall-clock time: it needs a [[test]] target "
                "of its own, not a module of a shared program"
            )
        gpu, timing = target_facts(ws, actual[key])
        if "cpu" in flags:
            gpu = False
        if gpu and tier != "gpu":
            out.append(f"line {n}: {crate}/{target} uses the GPU but is tier '{tier}' (want gpu)")
        if not gpu and tier == "gpu":
            out.append(f"line {n}: {crate}/{target} is tier gpu but its sources name no GPU marker")
        if timing and "timing" not in flags:
            out.append(f"line {n}: {crate}/{target} calls .elapsed() but has no 'timing' flag")
        if not timing and "timing" in flags:
            out.append(f"line {n}: {crate}/{target} has the 'timing' flag but no .elapsed()")
    for key, files in actual.items():
        if key not in seen:
            gpu, timing = target_facts(ws, files)
            row = "\t".join([key[0], key[1], "gpu" if gpu else "fast", "timing" if timing else "-", "-"])
            out.append(f"missing row for {key[0]}/{key[1]} ({files[0]}); suggested: {row}")
    # The modules of one program share a tier, so the picker can still leave a whole tier out.
    tiers = {}
    for crate, target, tier, _flags, _why, _n in rows:
        if (crate, target) in program:
            tiers.setdefault((crate, program[(crate, target)]), set()).add(tier)
    for (crate, prog), ts in sorted(tiers.items()):
        if len(ts) > 1:
            out.append(f"{crate}/{prog}: the modules of one test program must share a tier, found {', '.join(sorted(ts))}")
    # A `#[test]` in a program's root is in no unit: no row, tier or timing check would cover it.
    for p, t, src in ws.test_targets():
        if (p, t) in programs:
            code = strip_comments(strip_block_comments(ws.read(src) or ""))
            if TEST_ATTR_RE.search(code):
                out.append(
                    f"{src}: the root of the test program {p}/{t} holds a #[test]; move it into a "
                    "module of the program (a test in the root is in no unit of the table)"
                )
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


def packages_with(ws, needle, include_tests=False):
    """Packages whose Rust sources contain `needle` (outside `tests/` unless `include_tests`)."""
    out = []
    for p in ws.packages:
        tests_dir = posix_join(ws.dir[p], "tests") + "/"
        for f in ws.package_rs_files(p):
            if not include_tests and f.startswith(tests_dir):
                continue
            if needle in (ws.read(f) or ""):
                out.append(p)
                break
    return out


def assets_packages(ws):
    """Packages whose comment-stripped Rust sources contain `assets`."""
    out = []
    for p in ws.packages:
        for f in ws.package_rs_files(p):
            if "assets" in strip_comments(strip_block_comments(ws.read(f) or "")):
                out.append(p)
                break
    return out


def packages_naming_key(ws, key, include_tests=False):
    """Packages whose comment-stripped Rust sources contain `key`."""
    out = []
    for p in ws.packages:
        tests_dir = posix_join(ws.dir[p], "tests") + "/"
        for f in ws.package_rs_files(p):
            if not include_tests and f.startswith(tests_dir):
                continue
            if key in strip_comments(strip_block_comments(ws.read(f) or "")):
                out.append(p)
                break
    return out


def packages_naming(ws, path):
    """Packages whose sources outside `tests/` name the file by its last two path parts."""
    key = "/".join(path.split("/")[-2:])
    return packages_naming_key(ws, key, include_tests=False)


ASSET_DIR_ROUTES = (
    ("assets/terrain/", ("sf_render", "sf_terrain_gen")),
    ("assets/audio/sfx/", ("sf_audio", "sf_game", "sf_sound_gen")),
    ("assets/audio/music/", ("sf_audio", "sf_game", "sf_music_gen")),
    ("assets/audio/voice/briefing/", ("sf_audio", "sf_game", "sf_cutscene")),
    ("assets/audio/voice/", ("sf_audio", "sf_game", "sf_voice_gen")),
    ("assets/audio/", ("sf_audio", "sf_game", "sf_music_gen")),
)


def _route_asset_path(ws, path, fallback_assets_users):
    """Route an `assets/` path selectively before falling back to `assets_packages(ws)`."""
    if path.startswith("assets/shaders/"):
        name = os.path.basename(path)
        hits = packages_naming_key(ws, name, include_tests=False)
        if not hits:
            hits = [p for p in ("sf_render",) if p in ws.packages]
        return hits, f"{path}: shader routed to {', '.join(hits) or 'none'}", fallback_assets_users
    if path.startswith("assets/scenarios/"):
        pkgs = ("sf_headless", "sf_data") if path.endswith("/match.ron") else ("sf_headless",)
        hits = [p for p in pkgs if p in ws.packages]
        return hits, f"{path}: assets/scenarios/ routed to {', '.join(hits) or 'none'}", fallback_assets_users
    for prefix, pkgs in ASSET_DIR_ROUTES:
        if path.startswith(prefix):
            hits = [p for p in pkgs if p in ws.packages]
            return hits, f"{path}: {prefix} routed to {', '.join(hits) or 'none'}", fallback_assets_users
    if path.startswith("assets/config/"):
        hit_set = set(packages_naming(ws, path))
        name = os.path.basename(path)
        if name:
            hit_set.update(packages_naming_key(ws, name, include_tests=False))
        hits = [p for p in ws.packages if p in hit_set]
        if hits:
            return hits, f"{path}: config named in {', '.join(hits)}", fallback_assets_users
    if fallback_assets_users is None:
        fallback_assets_users = assets_packages(ws)
    note = f"assets/ changed: packages whose sources name 'assets': " + ", ".join(fallback_assets_users)
    return fallback_assets_users, note, fallback_assets_users


def touched_packages(ws, paths):
    """(T, notes, warnings) for the changed paths."""
    touched, notes, warnings = set(), [], []
    assets_users = content_users = None
    for path in paths:
        path = path.replace("\\", "/")
        p = ws.package_of(path)
        if p:
            touched.add(p)
            if not path.endswith(".rs") and os.path.basename(path) != "Cargo.toml":
                # A fixture or golden of one package can be read by another (sf_data's lib tests
                # read tools/sf_headless/tests/fixtures/normal_old.ron).
                for q in packages_naming(ws, path):
                    if q != p and q not in touched:
                        touched.add(q)
                        notes.append(f"{path}: named in the non-test sources of {q}")
        elif path in ALL_PACKAGES_PATHS or path.startswith(".cargo/"):
            touched.update(ws.packages)
            notes.append(f"{path}: build setup, every package")
        elif path.startswith("assets/"):
            hits, note, assets_users = _route_asset_path(ws, path, assets_users)
            if note not in notes:
                notes.append(note)
            touched.update(hits)
        elif path.startswith("content/"):
            # Read at run time, often through a built path (`format!("content/missions/{m}.md")`).
            if content_users is None:
                content_users = packages_with(ws, "content/", include_tests=True)
                notes.append("content/ changed: packages whose sources name 'content/': " + ", ".join(content_users))
            touched.update(content_users)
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


def is_render_input(path, lock_diff):
    if path.startswith(RENDER_PREFIXES):
        return True
    if path.startswith("assets/config/") and any(w in os.path.basename(path) for w in RENDER_CONFIG_WORDS):
        return True
    if path == "Cargo.lock":
        # Unknown diff (--paths): assume it may move wgpu.
        return lock_diff is None or "wgpu" in lock_diff
    return False


def pin_reason(ws, p, files, changed):
    """Why a `pin` target must run: its generator's sources or a generated family it names changed."""
    gen_src = posix_join(ws.dir[p], "src") + "/"
    if any(c.startswith(gen_src) for c in changed):
        return "its generator changed"
    families = sorted({m.group(1) for c in changed for m in [GENERATED_RE.match(c)] if m})
    if not families:
        return None
    text = "\n".join(ws.read(f) or "" for f in files)
    named = [f for f in families if f in text]
    if named:
        return "generated " + ", ".join(named) + " changed"
    return None


def resolve_also(ws, also):
    """`--also crate/x` names a unit (`sf_game/gpu::ai_screenshot` or a standalone target), a test
    program (all its units), or a bare module of a program (`sf_game/ai_screenshot`, the old target
    name). Returns the set of units."""
    units = [(p, u, t) for p, u, _, t in ws.units()]
    out = set()
    for a in sorted(also):
        p, name = a
        hit = {(q, u) for q, u, t in units if q == p and (u == name or t == name)}
        if not hit:
            hit = {(q, u) for q, u, t in units if q == p and u != t and u.split("::", 1)[1] == name}
        if not hit:
            raise SystemExit(f"--also {p}/{name}: no such test target or module")
        out |= hit
    return out


def distances(ws, touched):
    """How many dependency steps each package is away from the nearest touched one."""
    out, ring, step = {}, set(touched), 0
    while ring:
        out.update(dict.fromkeys(ring, step))
        ring = {p for p in ws.packages if p not in out and any(d in ring for d in ws.deps[p])}
        step += 1
    return out


def apply_budget(ws, touched, rdeps, chosen, cuttable, budget, costs):
    """`(estimated seconds, cut)`: the estimate of what stays, and the `(package, unit, seconds)`
    left to CI. `cuttable` holds the chosen units that may be cut; the lib and bin tests of the
    crates in `rdeps` may be too (not the lib of `JUDGE_LIBS`), and nothing else. `budget` is in minutes, 0 = no limit."""
    program = {(p, u): t for p, u, _, t in ws.units()}
    linked = set()

    def cost(p, u):
        seconds = costs.get((p, u), UNIT_SECONDS)
        if u == "doc":
            return seconds
        if u == "bins":
            return seconds + LINK_SECONDS * sum(k == "bin" for k, _, _ in ws.targets[p])
        return seconds + (0 if (p, program.get((p, u), u)) in linked else LINK_SECONDS)

    def crate_units(p):
        return [u for u, kind in (("lib", "lib"), ("bins", "bin")) if ws.has_kind(p, kind)]

    total = 0.0
    keep = [(p, u) for p in ws.packages if p in touched for u in crate_units(p)]
    keep += [(p, "doc") for p in ws.packages if p in touched and ws.has_kind(p, "lib")]
    judge_libs = [(p, "lib") for p in ws.packages if p in rdeps and p in JUDGE_LIBS and ws.has_kind(p, "lib")]
    keep += judge_libs + sorted(chosen - cuttable)
    for p, u in keep:
        total += cost(p, u)
        linked.add((p, program.get((p, u), u)))
    far = distances(ws, touched)
    rest = [(p, u) for p in ws.packages if p in rdeps for u in crate_units(p) if (p, u) not in judge_libs]
    rest += sorted(cuttable)
    cut = []
    for p, u in sorted(rest, key=lambda x: (far[x[0]], cost(*x), ws.packages.index(x[0]), x[1])):
        seconds = cost(p, u)
        if budget and total + seconds > budget * 60:
            cut.append((p, u, seconds))
            continue
        total += seconds
        linked.add((p, program.get((p, u), u)))
    return total, cut


def select(ws, rows, paths, also=(), lock_diff=None, budget=0, costs=None):
    """The plan: per package the cargo arguments, plus the skipped units and the notes."""
    tier = {(c, t): (tr, fl) for c, t, tr, fl, _, _ in rows}
    changed = sorted({p.replace("\\", "/") for p in paths})
    touched, notes, warnings = touched_packages(ws, changed)
    rdeps = ws.reverse_deps(touched)
    also = resolve_also(ws, also)
    units = ws.units()
    known = {(p, u) for p, u, _, _ in units}
    named_files = [p for p in changed if not p.endswith(".rs")]
    tests_rs = any(p.endswith(".rs") and ("/tests/" in p or p.startswith("tests/")) for p in changed)
    pins = [(p, u, files) for p, u, files, _ in units if "pin" in tier.get((p, u), ("fast", ()))[1]]
    # A generated family no pin unit names (e.g. a new set_vN): every pin unit runs.
    families = {m.group(1) for c in changed for m in [GENERATED_RE.match(c)] if m}
    unnamed = {f for f in families if not any(f in "\n".join(ws.read(x) or "" for x in fs) for _, _, fs in pins)}
    # A changed file of a program that belongs to none of its units (its main.rs, a shared
    # fixture) selects every unit of that program.
    shared_changed = set()
    for p, t, _ in ws.test_targets():
        own = {f for q, _, fs, tt in units if (q, tt) == (p, t) for f in fs}
        if any(f in changed and f not in own for f in ws.program_files(p, t)):
            shared_changed.add((p, t))
    chosen = set()
    reasons = {}
    for p, u, files, t in units:
        tr, fl = tier.get((p, u), ("fast", ()))
        why = None
        if (p, u) in also:
            why = "--also"
        elif any(f in changed for f in files):
            why = "its sources changed"
        elif (p, t) in shared_changed:
            why = f"a shared file of test program {t} changed"
        elif names_changed_file(ws, files, named_files, p):
            why = "it names a changed file"
        elif "scan-tests" in fl and tests_rs:
            why = "a .rs file under tests/ changed"
        elif "pin" in fl and (pin_reason(ws, p, files, changed) or unnamed):
            why = pin_reason(ws, p, files, changed) or ("generated " + ", ".join(sorted(unnamed)) + " changed")
        elif tr == "fast" and (p in touched or p in rdeps):
            why = "fast"
        if why:
            chosen.add((p, u))
            reasons[(p, u)] = why
    cuttable = {
        (p, u)
        for (p, u), why in reasons.items()
        if why == "fast" and p not in touched and "judge" not in tier.get((p, u), ("fast", ()))[1]
    }
    seconds, cut = apply_budget(ws, touched, rdeps, chosen, cuttable, budget, costs or {})
    over = {(p, u) for p, u, _ in cut}
    chosen -= over
    commands = []
    for p in ws.packages:
        args = []
        partial = []
        if p in touched or p in rdeps:
            if ws.has_kind(p, "lib") and (p, "lib") not in over:
                args.append("--lib")
            if any(k == "bin" for k, _, _ in ws.targets[p]) and (p, "bins") not in over:
                args.append("--bins")
        for kind, t, _ in ws.targets[p]:
            if kind != "test":
                continue
            mine = [u for q, u, _, tt in units if (q, tt) == (p, t)]
            picked = [u for u in mine if (p, u) in chosen]
            if picked and len(picked) == len(mine):
                args += ["--test", t]
            elif picked:
                # Part of a program: cargo's name filter, one `<module>::` per unit (a substring
                # match, so a module whose name ends in another's may run along; never fewer).
                partial.append((p, ["--test", t, "--"] + [u.split("::", 1)[1] + "::" for u in picked]))
        if args:
            commands.append((p, args))
        commands.extend(partial)
        if p in touched and ws.has_kind(p, "lib"):
            commands.append((p, ["--doc"]))
    skipped = [(p, u, tier.get((p, u), ("fast", ()))[0]) for p, u, _, _ in units if (p, u) not in chosen | over]
    render = [c for c in changed if is_render_input(c, lock_diff)]
    if render:
        look = [
            f"{p}/{t}"
            for p, t, tr in skipped + [(p, u, "fast") for p, u, _ in cut]
            if tr == "gpu" or "look" in tier.get((p, t), ("fast", ()))[1]
        ]
        if look:
            warnings.append(
                f"render inputs changed ({', '.join(render[:3])}{', ...' if len(render) > 3 else ''}) and "
                f"{len(look)} gpu/look targets are skipped: add --also crate/target for the WP's look "
                "targets, or say in the PR body in one sentence why none"
            )
    return {
        "touched": sorted(touched, key=ws.packages.index),
        "rdeps": sorted(rdeps, key=ws.packages.index),
        "commands": commands,
        "selected": sorted(chosen),
        "reasons": reasons,
        "skipped": skipped,
        "over_budget": cut,
        "seconds": seconds,
        "budget": budget,
        "total": len(known),
        "notes": notes,
        "warnings": warnings,
    }


def names_changed_file(ws, sources, files, package=None):
    """True when the target's sources name a changed non-`.rs` file by its last two path parts
    (e.g. `include_str!("../../../docs/bench/README.md")` names `bench/README.md`), or, for a
    file under `content/` or inside a package, name its directory by its last two parts (a path
    built with `format!`, e.g. `content/missions/{m}.md` or `tests/golden`). The directory rule
    for a file inside a package holds only for targets of that same `package` (`tests/fixtures`
    names a different directory in every crate); readers in other crates are found by the literal
    last-two-parts match above and by `packages_naming`."""
    if not files:
        return False
    text = "\n".join(strip_comments(ws.read(f) or "") for f in sources)
    for p in files:
        if "/".join(p.split("/")[-2:]) in text:
            return True
        parent = p.split("/")[:-1]
        own = ws.package_of(p)
        if len(parent) >= 2 and (p.startswith("content/") or (own and own == package)):
            d = "/".join(parent[-2:])
            if d + "/" in text or d + '"' in text:
                return True
    return False


def strip_comments(text):
    """Rust source without `//` line comments (a doc file named in a comment is not read)."""
    return LINE_COMMENT_RE.sub("", text)


def strip_block_comments(text):
    """Rust source with every `/* ... */` comment (nested ones too) blanked; the newlines inside
    stay, so line numbers do not move. Strings are not parsed: a `/*` inside a string literal
    would start a comment here (none in the workspace's test roots)."""
    out, depth, i, n = [], 0, 0, len(text)
    while i < n:
        two = text[i : i + 2]
        if two == "/*":
            depth += 1
            i += 2
        elif two == "*/" and depth:
            depth -= 1
            i += 2
        else:
            if depth == 0 or text[i] == "\n":
                out.append(text[i])
            i += 1
    return "".join(out)


def cargo_line(package, args, jobs, configs=()):
    cfg = [x for c in configs for x in ("--config", c)]
    return ["cargo", "test"] + cfg + ["--no-fail-fast", "-j", str(jobs), "-p", package] + args


def changed_paths(root, base):
    """Changed paths since the merge base with `base`, plus uncommitted and untracked files. No
    rename detection (a file moved out of crate A touches A too), NUL-separated (spaces)."""
    mb = git_out(root, "merge-base", "HEAD", base).strip()
    paths = set()
    for args in (
        ("diff", "--name-only", "--no-renames", "-z", mb),
        ("diff", "--name-only", "--no-renames", "-z", "HEAD"),
        ("ls-files", "-o", "--exclude-standard", "-z"),
    ):
        paths.update(x for x in git_out(root, *args).split("\0") if x)
    return sorted(paths)


def lock_diff_text(root, base):
    mb = git_out(root, "merge-base", "HEAD", base).strip()
    return git_out(root, "diff", mb, "--", "Cargo.lock")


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
    if plan["over_budget"]:
        w("SKIPPED (over budget, CI runs them):")
        for p, u, seconds in plan["over_budget"]:
            w(f"  {p}/{u}\test. {seconds:.0f} s")
    w(f"selected {len(plan['selected'])} of {plan['total']} targets")
    limit = f"of budget {plan['budget']:g}" if plan["budget"] else "(no budget)"
    w(f"estimated run {plan['seconds'] / 60:.1f} min {limit}; {len(plan['over_budget'])} units left to CI")


def budget_minutes(text):
    value = float(text)
    if not 0 <= value < float("inf"):
        raise argparse.ArgumentTypeError("minutes, 0 or more (0 = no limit)")
    return value


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="check the table against the workspace")
    ap.add_argument("--base", default="origin/main", help="the PR's base branch")
    ap.add_argument("--also", action="append", default=[], metavar="CRATE/TARGET")
    ap.add_argument("--paths", nargs="*", help="use these changed paths instead of git")
    ap.add_argument("--run", action="store_true", help="run the commands in the slot's target directory")
    ap.add_argument("--budget", type=budget_minutes, default=DEFAULT_BUDGET, metavar="MINUTES", help="leave tests of dependent crates to CI above this estimate (default 15; 0 = no limit)")
    ap.add_argument("--slot", default=os.environ.get("SF_SLOT", "a"), help="builder slot (a or b): target directory $SF_TARGET_ROOT/<slot>")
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
        offences = check(ws, table_text) + parse_costs(ws.read(COSTS) or "")[1]
        n = len(ws.units())
        if offences:
            print(f"{TABLE}: {len(offences)} problem(s):")
            for o in offences:
                print("  " + o)
            return 1
        print(f"{TABLE}: ok, {n} test targets and program modules, each listed once")
        return 0
    rows, errors = parse_table(table_text)
    costs, cost_errors = parse_costs(ws.read(COSTS) or "")
    errors += cost_errors
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    also = []
    for s in a.also:
        if "/" not in s:
            raise SystemExit(f"--also {s}: expected CRATE/TARGET")
        also.append(tuple(s.split("/", 1)))
    paths = a.paths if a.paths is not None else changed_paths(root, a.base)
    lock_diff = None
    if a.paths is None and "Cargo.lock" in paths:
        lock_diff = lock_diff_text(root, a.base)
    plan = select(ws, rows, paths, also, lock_diff, a.budget, costs)
    print_plan(plan, a.jobs, configs=a.config)
    if not a.run or not plan["commands"]:
        return 0
    target, top = slot_guard(root, a.slot)
    env = dict(os.environ, CARGO_TARGET_DIR=target)
    # The slot's target dir is outside the worktree, so `assets/` is not found above the test
    # executable (sf_engine AssetRoot::resolve); point the tests at this worktree's assets.
    env["SF_ASSETS"], note = assets_env(os.environ.get("SF_ASSETS"), top)
    print(note, flush=True)
    if os.environ.get("SF_TEST_GPU") == "hardware":
        print("SF_TEST_GPU=hardware is set: GPU tests draw on this machine's video card", flush=True)
    failed = []
    for p, args in plan["commands"]:
        cmd = cargo_line(p, args, a.jobs, a.config)
        print(f"+ CARGO_TARGET_DIR={target} " + " ".join(cmd), flush=True)
        if subprocess.run(cmd, cwd=top, env=env).returncode != 0:
            failed.append(" ".join(cmd))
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
