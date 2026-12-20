#!/usr/bin/env python3
"""Run cargo in a persistent per-slot target directory (WP0.10, WP0.113).

    python -I scripts/cargo_slot.py <slot> <cargo args...>
    e.g. python -I scripts/cargo_slot.py a clippy -j 2 -p sf_render --all-targets -- -D warnings

The target directory is $SF_TARGET_ROOT/<slot> (default root C:/sf-target), so a builder slot
keeps its compiled dependencies from one work package to the next instead of starting a cold
target directory per worktree. One slot is used by one builder at a time, never by two at once.

Stale-build guard: cargo decides whether a workspace crate is fresh by file mtimes. The slot's
`.sf-worktree` marker records `<worktree_path>\n<HEAD_sha>\n<dirty>` on every run (where `<dirty>`
is `1` if any build-input file is modified or untracked, else `0`). When the marker names another
worktree, we touch only build-input paths (see `BUILD_INPUT_PREFIXES` and `BUILD_INPUT_FILES`)
intersected with `git diff --name-only <last_sha> HEAD` plus dirty/untracked files under those
prefixes — falling back to all tracked and untracked build-input files if `<last_sha>` is
unknown/missing/invalid, `<dirty>` is `1`, `HEAD` is unborn, or the marker is missing/legacy
(1-line or 2-line). Non-build assets (PNGs, GLBs, OGGs, docs, screenshots) are never touched.
"""

import os
import re
import subprocess
import sys
import time

BUILD_INPUT_PREFIXES = (
    "crates/",
    "tools/",
    "assets/shaders/",
    "assets/config/",
    "assets/matches/",
    "assets/campaigns/",
    "assets/ai/",
    "assets/fonts/",
    ".cargo/",
)
BUILD_INPUT_FILES = (
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "assets/ui/pictures/recipe.ron",
    "assets/ui/pictures/pictures.ron",
    "docs/bench/README.md",
)
SLOT_WARN_BYTES = 25 * 1024 * 1024 * 1024  # 25 GB
SIZE_CHECK_MAX_FILES = 50_000
SIZE_CHECK_MAX_SECONDS = 2.0


def posix_join(*parts):
    return "/".join(p for p in parts if p)


def git_out(root, *a):
    return subprocess.run(["git", *a], cwd=root, check=True, capture_output=True).stdout.decode("utf-8")


def is_build_input(path):
    p = path.replace("\\", "/")
    return p in BUILD_INPUT_FILES or p.startswith(BUILD_INPUT_PREFIXES)


def parse_marker(text):
    """Parse `.sf-worktree` marker content: `<worktree_path>\\n<HEAD_sha>\\n<dirty>`.
    Returns `(top, sha, dirty)` where missing/legacy 1- or 2-line markers report `dirty=True`."""
    lines = [line.strip() for line in text.splitlines()]
    while lines and not lines[-1]:
        lines.pop()
    if not lines:
        return "", "", True
    if len(lines) == 1:
        return lines[0], "", True
    if len(lines) == 2:
        return lines[0], lines[1], True
    return lines[0], lines[1], lines[2] != "0"


def _head_sha(top):
    """Return HEAD commit SHA, or empty string on an unborn branch."""
    res = subprocess.run(["git", "rev-parse", "--verify", "HEAD"], cwd=top, capture_output=True)
    if res.returncode != 0:
        return ""
    return res.stdout.decode("utf-8").strip()


def is_dirty_build_inputs(top):
    """Return True if HEAD is unborn or any build-input file is modified or untracked."""
    if not _head_sha(top):
        return True
    for args in (
        ("diff", "--name-only", "--no-renames", "-z", "HEAD"),
        ("ls-files", "-o", "--exclude-standard", "-z"),
    ):
        for path in git_out(top, *args).split("\0"):
            if path and is_build_input(path):
                return True
    return False


def _valid_commit(top, sha):
    if not sha or not re.fullmatch(r"[0-9a-fA-F]{7,40}", sha):
        return False
    res = subprocess.run(
        ["git", "cat-file", "-e", f"{sha}^{{commit}}"],
        cwd=top,
        capture_output=True,
    )
    return res.returncode == 0


def build_input_paths_to_touch(top, last_sha):
    """Return sorted relative build-input paths to touch when switching worktrees."""
    if _head_sha(top) and _valid_commit(top, last_sha):
        paths = set()
        for args in (
            ("diff", "--name-only", "--no-renames", "-z", last_sha, "HEAD"),
            ("diff", "--name-only", "--no-renames", "-z", "HEAD"),
            ("ls-files", "-o", "--exclude-standard", "-z"),
        ):
            paths.update(x for x in git_out(top, *args).split("\0") if x)
        return sorted(p for p in paths if is_build_input(p))
    # Fallback: all tracked and untracked (non-ignored) build-input files.
    paths = set()
    for args in (
        ("ls-files", "-z"),
        ("ls-files", "-o", "--exclude-standard", "-z"),
    ):
        paths.update(x for x in git_out(top, *args).split("\0") if x)
    return sorted(p for p in paths if is_build_input(p))


def _check_slot_size(target, slot, out):
    """Cheap bounded check: warn if slot directory exceeds 25 GB without stalling cargo."""
    deadline = time.monotonic() + SIZE_CHECK_MAX_SECONDS
    total = 0
    seen = 0
    for dirpath, _dirnames, filenames in os.walk(target):
        for name in filenames:
            seen += 1
            if seen > SIZE_CHECK_MAX_FILES or time.monotonic() > deadline:
                return
            try:
                total += os.path.getsize(os.path.join(dirpath, name))
            except OSError:
                continue
            if total > SLOT_WARN_BYTES:
                gb = total / (1024 * 1024 * 1024)
                print(
                    f"cargo-slot: WARNING: slot {slot} ({target}) is > {gb:.1f} GB (> 25 GB); "
                    "consider pruning stale artifacts",
                    file=out,
                )
                return


def assets_env(inherited, top):
    """SF_ASSETS for a slot run and the line to print: an unset or empty value becomes this
    worktree's `assets/`; an inherited other value is kept, with a warning."""
    own = posix_join(top, "assets")
    if not inherited:
        return own, f"SF_ASSETS={own}"
    if inherited.replace("\\", "/").rstrip("/") != own:
        return inherited, f"WARNING: SF_ASSETS={inherited} is inherited and is not {own}"
    return inherited, f"SF_ASSETS={inherited}"


def slot_guard(root, slot, target_root=None, out=None, check_size=True):
    """Ensure slot target dir exists, touch stale build-input files when switching worktrees,
    and update the `.sf-worktree` marker. Returns `(target, top)`."""
    out = out or sys.stdout
    if not slot or re.search(r"[^A-Za-z0-9_-]", slot):
        raise SystemExit(f"cargo-slot: bad slot name '{slot}'")
    top = git_out(root, "rev-parse", "--show-toplevel").strip()
    head_sha = _head_sha(top)
    target_root = target_root or os.environ.get("SF_TARGET_ROOT") or "C:/sf-target"
    target = posix_join(target_root.replace("\\", "/").rstrip("/"), slot)
    os.makedirs(target, exist_ok=True)
    marker = os.path.join(target, ".sf-worktree")
    last_top, last_sha, last_dirty = "", "", True
    if os.path.exists(marker):
        with open(marker, encoding="utf-8") as f:
            last_top, last_sha, last_dirty = parse_marker(f.read())
    if last_top != top:
        use_diff = (not last_dirty) and bool(head_sha) and _valid_commit(top, last_sha)
        to_touch = build_input_paths_to_touch(top, last_sha if use_diff else "")
        reason = f"diff from {last_sha[:8]}" if use_diff else "all tracked build inputs"
        print(
            f"cargo-slot: slot {slot} ({target}) last used by '{last_top or 'nothing'}': "
            f"touching {len(to_touch)} build-input file(s) ({reason})",
            file=out,
        )
        for rel in to_touch:
            full = os.path.join(top, rel)
            if os.path.exists(full):
                os.utime(full, None)
    else:
        print(f"cargo-slot: slot {slot} ({target}), same worktree, no touch", file=out)
    dirty = "1" if is_dirty_build_inputs(top) else "0"
    with open(marker, "w", encoding="utf-8", newline="\n") as f:
        f.write(f"{top}\n{head_sha}\n{dirty}")
    if check_size:
        _check_slot_size(target, slot, out)
    return target, top


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)
    if len(args) < 2:
        print("usage: cargo_slot.py <slot> <cargo args...>", file=sys.stderr)
        return 2
    slot, cargo_args = args[0], args[1:]
    top = git_out(os.getcwd(), "rev-parse", "--show-toplevel").strip()
    target, top = slot_guard(top, slot)
    env = dict(os.environ, CARGO_TARGET_DIR=target)
    env["SF_ASSETS"], note = assets_env(os.environ.get("SF_ASSETS"), top)
    print(f"cargo-slot: {note}", flush=True)
    return subprocess.run(["cargo"] + cargo_args, cwd=top, env=env).returncode


if __name__ == "__main__":
    sys.exit(main())
