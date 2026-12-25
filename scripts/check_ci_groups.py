#!/usr/bin/env python3
"""Every test target of the workspace runs in exactly one group of the CI job `test` (WP0.114).

    python -I scripts/check_ci_groups.py

Reads the job `test` of `.github/workflows/ci.yml` and the targets from `cargo metadata`, works out
which targets each group's `cargo test` commands run, and fails when a target (lib, bin, example,
integration test, doc tests) runs in no group or in two, when a command names a package or test
that does not exist, when a group has no step or a step names a group that does not exist, and when
a cache family has no or two groups that save it. So that a group cannot lose its tests on one
system or stop counting, it also refuses any step condition but `matrix.group == 'x'` (several with
`||`, with or without `!cancelled()`) and the `runner.os == 'Linux'` of the driver step, a condition
on the whole job, `continue-on-error` and a matrix `exclude`. It refuses an `apt-get install` in any
job: `scripts/ci-apt-install.sh` does that. The release and smoke commands, which
no target count covers, must stand in their job word for word (`REQUIRED`; the release ones, in the job `headless` since
WP0.114f, are `REQUIRED_HEADLESS`, which also has to run on both systems). Two groups may share a target only as `-- X` and
`-- --skip X` with the same X. A command with such a filter must end in `| bash scripts/ci-min-tests.sh N` in a step with
`shell: bash`: that fails when fewer than N tests passed, so a filter that matches nothing is red and not an empty green job.
A test program with modules (`tests/<name>/main.rs`, sf_game `gpu`) may be cut by module filters, `-- a:: b::` in one group and
`-- --skip a:: --skip b::` in the rest: every `mod x;` of its main.rs must then run in exactly one group, and a filter that matches no
module is an offence (WP0.114f-2). The `os` line of the job `test` is pinned, and `shell: bash {0}` (no pipefail) is not `shell: bash`.
`--release` commands run a target a second time in another profile and are not counted. Standard library only, so the workflow is read by its layout, not as YAML: a
`cargo test` argument this script does not know is an offence, never skipped.
"""

import fnmatch
import os
import re
import shlex
import sys

_SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
if _SCRIPTS_DIR not in sys.path:
    sys.path.insert(0, _SCRIPTS_DIR)
from pick_tests import Workspace, load_metadata  # noqa: E402

WORKFLOW = ".github/workflows/ci.yml"
GROUP_REF_RE = re.compile(r"matrix\.group == '([^']+)'")
INCLUDE_RE = re.compile(r"^\s+- \{ group: ([\w-]+), cache: ([\w-]+), save: (true|false) \}$", re.M)
GROUP = r"matrix\.group == '[^']+'"
GROUPS = rf"(?:{GROUP}|\({GROUP}(?: \|\| {GROUP})+\))"
CONDITION_RE = re.compile(rf"{GROUP}|\$\{{\{{ !cancelled\(\) && {GROUPS} \}}\}}")
DRIVER_CONDITION = "runner.os == 'Linux'"
# (pattern, what it is) of the job lines that would let a group lose tests or fail unseen.
FORBIDDEN = (
    (re.compile(r"^\s*(?:- )?continue-on-error:.*$", re.M), "continue-on-error"),
    (re.compile(r"^\s*exclude:.*$", re.M), "a matrix exclude"),
    (re.compile(r"^    if:.*$", re.M), "a condition on the whole job"),
)
# WP0.114f-2: the `os` line of the job `test` (a pull request runs Linux only, `main` both) is pinned.
OS_LINE = (
    "        os: ${{ fromJSON(github.event_name == 'pull_request' && '[\"ubuntu-latest\"]' || "
    "'[\"ubuntu-latest\",\"windows-latest\"]') }}"
)
# WP0.114d: packages come in through the script with a time budget, in every job.
APT_INSTALL_RE = re.compile(r"\bapt(?:-get)?[ \t](?:[^\n;&|]*[ \t])?install\b")
# A one-line `run: x` is a YAML plain scalar: `: ` or ` #` in it makes the whole file invalid (no job starts).
INLINE_RUN_RE = re.compile(r"^\s*(?:- )?run: (?![|>])(.*)$", re.M)
# WP0.114f: a name filter is followed by this, in a step with `shell: bash` (pipefail).
GUARD_RE = re.compile(r" \| bash scripts/ci-min-tests\.sh ([1-9][0-9]*)$")
# Command lines that prove something no other check sees. An intended change edits this list too.
REQUIRED = (
    "scripts/ci-apt-install.sh mesa-vulkan-drivers libasound2-dev xvfb libxkbcommon-x11-0",
    'xvfb-run -a -s "-screen 0 1920x1080x24" cargo run -p sf_demo -- "$@"',
    'cargo run -p sf_demo -- "$@"',
    "run --shots demo-out",
    'for shot in close_up middle whole_map; do test -s "demo-out/$shot.png"; done',
    "run --bench --windowed --frames 300 --out demo-out/bench.json",
    "test -s demo-out/bench.json",
    "grep -q '\"samples\": 300' demo-out/bench.json",
    "grep -q '\"combat\": false' demo-out/bench.json",
    "run --bench --fight --windowed --frames 300 --out demo-out/bench-fight.json",
    "test -s demo-out/bench-fight.json",
    "grep -q '\"samples\": 300' demo-out/bench-fight.json",
    "grep -q '\"combat\": true' demo-out/bench-fight.json",
    "grep -q '\"skirmish_units\": 720' demo-out/bench-fight.json",
    "grep -q '\"fx_events\": [1-9]' demo-out/bench-fight.json",
    "grep -Eq '\"fx_dropped\": 0(,|$)' demo-out/bench-fight.json",
    'xvfb-run -a -s "-screen 0 1920x1080x24" cargo run -p sf_game -- --shots sandbox-out',
    "cargo run -p sf_game -- --shots sandbox-out",
    'for shot in close_up middle whole_map; do test -s "sandbox-out/$shot.png"; done',
    "timeout 400 xvfb-run -a -s \"-screen 0 1920x1080x24\" cargo run -p sf_game -- \"$@\"",
    'timeout 400 cargo run -p sf_game -- "$@"',
    'grep -Eq "$line" "$file" || { echo "::error::$file has no line \\"$line\\""; cat "$file"; exit 1; }',
    "run --menu start --windowed --exit-after $seconds 2>&1 | tee start-out/menu.txt",
    'need start-out/menu.txt "first frame with the menu" "first frame with the scene behind the menu" "$drawn"',
    "run --match --loading-screen --windowed --exit-after $seconds 2>&1 | tee start-out/match.txt",
    'need start-out/match.txt "first frame with the menu" "first frame of the match" "$drawn" "exit after ([2-9]|[1-9][0-9]+) ticks"',
    "code=0; run --menu start --windowed --map broken-map > start-out/broken.txt 2>&1 || code=$?",
    'test "$code" -eq 1',
    'need start-out/broken.txt "cannot load map broken-map"',
)
# The release-mode steps, in the job `headless` (WP0.114f): it runs on both systems for every pull request.
REQUIRED_HEADLESS = (
    "cargo test --release -p sf_math",
    "cargo test --release -p sf_data --test golden",
    "cargo test --release -p sf_sim",
)
# A step of the job `headless` that runs `cargo test` may be held back by nothing but a red step before it.
HEADLESS_CONDITIONS = ("", "${{ !cancelled() }}")


def job_text(text, name):
    """The text of the job `name`: from its key to the next job (comments between jobs left out)."""
    m = re.search(rf"^  {name}:\n(.*?)(?=^  [\w-]+:\n|\Z)", text, re.M | re.S)
    return re.sub(r"^\s*#.*\n", "", m.group(1), flags=re.M) if m else ""


def test_job(text):
    return job_text(text, "test")


def steps(job):
    """`(groups or None, run script, condition, shell)` of every step; None = it runs in every group."""
    out = []
    for part in re.split(r"^      - ", job.split("    steps:\n", 1)[-1], flags=re.M)[1:]:
        cond = re.search(r"^\s*if: (.*)$", part, re.M)
        groups = GROUP_REF_RE.findall(cond.group(1)) if cond else []
        run = re.search(r"^\s*(?:run: )(\|\n)?(.*)", part, re.M | re.S)
        shell = re.search(r"^\s*shell: (.*?)\s*$", part, re.M)
        out.append(
            (groups or None, run.group(2) if run else "", cond.group(1).strip() if cond else "", shell.group(1) if shell else "")
        )
    return out


def loop_args(script, ws, package):
    """The arguments of the `for f in <dir>/tests/*.rs` loop that fills the bash array `args`."""
    first = re.search(r"args=\((.*?)\)", script)
    skip = re.search(r"^\s*([\w|]+)\) ;;$", script, re.M)
    loop = re.search(r"for f in (\S+)/tests/\*\.rs; do", script)
    if not (first and skip and loop) or ws.dir.get(package) != loop.group(1):
        return None
    out = first.group(1).split()
    for kind, name, src in ws.targets[package]:
        in_loop = src == f"{loop.group(1)}/tests/{name}.rs"
        if kind == "test" and in_loop and name not in skip.group(1).split("|"):
            out += ["--test", name]
    return out


def modules_of(ws, package, kind, name):
    """The top-level modules of a test program `tests/<name>/main.rs` (its `mod x;` lines), else None."""
    if kind != "test":
        return None
    src = next((s for k, n, s in ws.targets[package] if k == "test" and n == name), "")
    text = ws.read(src) if src.endswith("/main.rs") else None
    mods = re.findall(r"^(?:pub )?mod (\w+);", text or "", re.M)
    return mods or None


def module_offences(where, modules, label):
    """A test program cut by module filters (`X::`, one per module): every module must be selected by
    exactly one group. libtest matches a filter as a substring of `<module>::<test>`, as here."""
    out, count = [], {m: [] for m in modules}
    for g, (how, tokens) in where:
        tokens = tokens.split()
        for t in tokens:
            if not any(t in m + "::" for m in modules):
                out.append(f"{label}: the filter {t} in the group {g} matches no module")
        for m in modules:
            if any(t in m + "::" for t in tokens) == (how == "only"):
                count[m].append(g)
    out += [
        f"{label} module {m} must run in exactly one group, runs in: {', '.join(gs) or 'none'}"
        for m, gs in count.items()
        if len(gs) != 1
    ]
    return out


def targets_of(ws, package):
    out = []
    for kind, name, _ in ws.targets[package]:
        if kind in ("test", "bin", "example"):
            out.append((kind, name))
        elif "lib" in kind.split("+"):
            out += [("lib", name), ("doc", name)]
    return out


def covered(ws, command, script):
    """`(targets, part, offences)` of one `cargo test` line: the `(package, kind, name)` it runs and
    the name filter (`None`, `("only", X)` or `("skip", X)`)."""
    try:
        words = shlex.split(command)[2:]
    except ValueError:  # an open quote, or a backslash at the end
        return [], None, [f"a cargo test command must stand whole on one line: {command}"]
    bad, packages, exclude, chosen = [], [], [], []
    workspace, part = False, None
    if "${args[@]}" in words:
        named = [words[i + 1] for i, w in enumerate(words) if w == "-p"]
        extra = loop_args(script, ws, named[0]) if named else None
        if extra is None:
            return [], None, [f"cannot read the loop that fills args: {command}"]
        i = words.index("${args[@]}")
        words[i : i + 1] = extra
    cargo, harness = words, []
    if "--" in words:
        i = words.index("--")
        cargo, harness = words[:i], words[i + 1 :]
    it = iter(cargo)
    for w in it:
        if w == "--workspace":
            workspace = True
        elif w == "-p":
            packages.append(next(it, ""))
        elif w == "--exclude":
            exclude.append(next(it, ""))
        elif w == "--release":
            pass  # the caller decides whether a release run is counted
        elif w == "--test":
            chosen.append(("test", next(it, "")))
        elif w in ("--lib", "--doc"):
            chosen.append((w[2:], "*"))
        elif w in ("--bins", "--examples"):
            chosen.append((w[2:-1], "*"))
        elif w != "--no-fail-fast":
            bad.append(f"unknown argument {w}: {command}")
    only, skip = [], []
    it = iter(harness)
    for w in it:
        if w == "--nocapture":
            continue
        if w == "--skip":
            skip.append(next(it, ""))
        elif w.startswith("-"):
            bad.append(f"unknown test argument {w}: {command}")
        else:
            only.append(w)
    if only and skip:
        bad.append(f"a command may name filters or --skip filters, not both: {command}")
    elif only or skip:
        # Several filters are one part, joined by a space (a filter has none); libtest ORs them.
        part = ("only", " ".join(only)) if only else ("skip", " ".join(skip))
    for p in packages + exclude:
        if p not in ws.packages:
            bad.append(f"no package {p} in the workspace: {command}")
    if workspace:
        packages = [p for p in ws.packages if p not in exclude]
    out = []
    for p in packages:
        if p not in ws.packages:
            continue
        mine = targets_of(ws, p)
        for kind, pattern in chosen:
            hit = [t for t in mine if t[0] == kind and fnmatch.fnmatchcase(t[1], pattern)]
            if kind == "test" and not hit:
                bad.append(f"{p} has no test target {pattern}: {command}")
            out += [(p,) + t for t in hit]
        if not chosen:
            out += [(p,) + t for t in mine]
    return out, part, bad


def yaml_offences(job, name):
    """What would make GitHub refuse the whole workflow, that this script can see (it reads no YAML)."""
    return [
        f"in the job `{name}` a one-line `run:` holds `: ` or ` #`, which is not YAML (use `run: |`): {m.group(1)}"
        for m in INLINE_RUN_RE.finditer(job)
        if ": " in m.group(1) or " #" in m.group(1)
    ]


def check_headless(ws, text):
    """The offences of the job `headless`: the release commands of `REQUIRED_HEADLESS` must be there, run on both
    systems and be well formed (a package or test that does not exist is an offence)."""
    job = job_text(text, "headless")
    if not job:
        return [f"{WORKFLOW}: there is no job `headless`"]
    out = [f"{what} is not allowed in the job `headless`: {m.group().strip()}" for r, what in FORBIDDEN for m in r.finditer(job)]
    out += yaml_offences(job, "headless")
    if not re.search(r"^        os: \[ubuntu-latest, windows-latest\]$", job, re.M):
        out.append("the job `headless` must run on both systems: `os: [ubuntu-latest, windows-latest]`")
    lines = set()
    for _, script, cond, _ in steps(job):
        lines.update(line.strip() for line in script.splitlines())
        for line in script.splitlines():
            line = line.strip()
            if not re.search(r"\bcargo test\b", line):
                continue
            if cond not in HEADLESS_CONDITIONS:
                out.append(f"a cargo test step of the job `headless` may only have the condition !cancelled(): {cond}")
            if not line.startswith("cargo test "):
                out.append(f"cannot read this command: {line}")
                continue
            out += covered(ws, line, script)[2]
    out += [f"this command line is gone from the job `headless`: {r}" for r in REQUIRED_HEADLESS if r not in lines]
    return out


def check(ws, text):
    """The list of offences; empty when every target runs in exactly one group."""
    job = test_job(text)
    m = re.search(r"^        group: \[(.*)\]$", job, re.M)
    if not m:
        return [f"{WORKFLOW}: the job `test` has no `group: [...]` line"]
    groups = [g.strip() for g in m.group(1).split(",")]
    out = [f"{what} is not allowed in the job `test`: {m.group().strip()}" for r, what in FORBIDDEN for m in r.finditer(job)]
    out += yaml_offences(job, "test") + check_headless(ws, text)
    if OS_LINE not in job.splitlines():
        out.append(f"the job `test` must have this line, so that a pull request runs Linux only: {OS_LINE.strip()}")
    commands = re.sub(r"^\s*#.*\n", "", text, flags=re.M)
    out += [f"install packages with scripts/ci-apt-install.sh, not: {m.group()}" for m in APT_INSTALL_RE.finditer(commands)]
    runs, used, lines = {}, set(), set()
    for in_groups, script, cond, shell in steps(job):
        driver = cond == DRIVER_CONDITION and "cargo" not in script
        if cond and not driver and not CONDITION_RE.fullmatch(cond):
            out.append(f"a step condition may only name groups and !cancelled(): {cond}")
        lines.update(line.strip() for line in script.splitlines())
        for g in in_groups or ():
            used.add(g)
            if g not in groups:
                out.append(f"a step names the group {g}, which the matrix does not have")
        for line in script.splitlines():
            line = line.strip()
            if not re.search(r"\bcargo test\b", line) or "--release" in line.split():
                continue
            if not line.startswith("cargo test "):
                out.append(f"cannot read this command: {line}")
                continue
            guard = GUARD_RE.search(line)
            targets, part, bad = covered(ws, line[: guard.start()] if guard else line, script)
            out += bad
            if part is not None and not guard:
                out.append(f"a name filter needs `| bash scripts/ci-min-tests.sh N` after it, so that a filter that matches nothing fails: {line}")
            if guard and shell != "bash":
                out.append(f"a step that ends in scripts/ci-min-tests.sh needs `shell: bash` (pipefail): {line}")
            for g in in_groups or groups:
                for t in targets:
                    runs.setdefault(t, []).append((g, part))
    out += [f"this command line is gone from the job `test`: {r}" for r in REQUIRED if r not in lines]
    out += [f"the group {g} has no step" for g in groups if g not in used]
    for p in ws.packages:
        for t in targets_of(ws, p):
            where = runs.get((p,) + t, [])
            parts = sorted(part for _, part in where if part)
            modules = modules_of(ws, p, t[0], t[1])
            if modules and parts and all(x.endswith("::") for _, tokens in parts for x in tokens.split()):
                # WP0.114f-2: a program cut by module (sf_game `gpu`): each module in exactly one group.
                out += module_offences([w for w in where if w[1]], modules, f"{p} {t[0]} {t[1]}")
                if len(parts) != len(where):
                    out.append(f"{p} {t[0]} {t[1]} runs whole in one group and by module in another")
                continue
            halves = len(where) == 2 == len(parts) and parts[0][0] != parts[1][0] and parts[0][1] == parts[1][1]
            if not (halves or (len(where) == 1 and not parts)):
                names = ", ".join(g + (f" ({' '.join(part)})" if part else "") for g, part in where)
                out.append(f"{p} {t[0]} {t[1]} must run in exactly one group, runs in: {names or 'none'}")
    caches = {}
    rows = INCLUDE_RE.findall(job)
    for g, cache, save in rows:
        caches.setdefault(cache, []).extend([g] if save == "true" else [])
    if sorted(g for g, _, _ in rows) != sorted(groups):
        out.append("every group needs exactly one `- { group: .., cache: .., save: .. }` line")
    out += [f"cache {c}: exactly one group must save it, found {len(s)}" for c, s in caches.items() if len(s) != 1]
    return out


def main():
    root = os.path.dirname(_SCRIPTS_DIR)
    ws = Workspace(load_metadata(root), root)
    offences = check(ws, ws.read(WORKFLOW) or "")
    if offences:
        print(f"{WORKFLOW}: {len(offences)} problem(s):")
        for o in offences:
            print("  " + o)
        return 1
    n = sum(len(targets_of(ws, p)) for p in ws.packages)
    print(f"{WORKFLOW}: ok, each of the {n} targets runs in exactly one group")
    return 0


if __name__ == "__main__":
    sys.exit(main())
