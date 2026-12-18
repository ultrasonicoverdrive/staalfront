#!/usr/bin/env bash
# Run cargo in a persistent per-slot target directory (WP0.10).
#
#   scripts/cargo-slot.sh <slot> <cargo args...>
#   e.g. scripts/cargo-slot.sh a clippy -j 2 -p sf_render --all-targets -- -D warnings
#
# The target directory is $SF_TARGET_ROOT/<slot> (default root C:/sf-target), so a builder slot
# keeps its compiled dependencies from one work package to the next instead of starting a cold
# target directory per worktree. One slot is used by one builder at a time, never by two at once.
#
# Stale-build guard: cargo decides whether a workspace crate is fresh by file mtimes. A new
# worktree checks files out with "now" as mtime, but a worktree that is older than the slot's
# last build (or a slot last used by another worktree) could otherwise be judged fresh and test
# stale code. So when the slot's marker names another worktree, every tracked file of this
# worktree is touched first, which forces cargo to rebuild the workspace crates (incremental
# compilation keeps that cheap); then the marker is rewritten.
# `scripts/pick_tests.py --run` has the same guard in Python (`slot_guard`) and starts cargo
# itself, because arguments passed through Git bash on Windows lose their inner quotes: change
# both together.
set -euo pipefail

if [ $# -lt 2 ]; then
  echo "usage: $0 <slot> <cargo args...>" >&2
  exit 2
fi
slot=$1
shift
case "$slot" in
  *[!A-Za-z0-9_-]*|"") echo "cargo-slot: bad slot name '$slot'" >&2; exit 2 ;;
esac

top=$(git rev-parse --show-toplevel)
root=${SF_TARGET_ROOT:-C:/sf-target}
export CARGO_TARGET_DIR="$root/$slot"
mkdir -p "$CARGO_TARGET_DIR"
marker="$CARGO_TARGET_DIR/.sf-worktree"

last=""
[ -f "$marker" ] && last=$(cat "$marker")
if [ "$last" != "$top" ]; then
  echo "cargo-slot: slot $slot ($CARGO_TARGET_DIR) last used by '${last:-nothing}': touching the tracked files of $top"
  (cd "$top" && git ls-files -z | xargs -0 touch -c --)
  printf '%s' "$top" > "$marker"
else
  echo "cargo-slot: slot $slot ($CARGO_TARGET_DIR), same worktree, no touch"
fi
cd "$top"
# The target dir is outside the worktree, so the tests' asset lookup (sf_engine AssetRoot,
# `assets/` above the executable) would miss; point it at this worktree's assets.
# An unset or empty value becomes this worktree's assets; another inherited value is kept
# with a warning (same rule as assets_env in scripts/pick_tests.py).
if [ -z "${SF_ASSETS:-}" ]; then
  export SF_ASSETS="$top/assets"
  echo "cargo-slot: SF_ASSETS=$SF_ASSETS"
elif [ "${SF_ASSETS%/}" != "$top/assets" ]; then
  echo "cargo-slot: WARNING: SF_ASSETS=$SF_ASSETS is inherited and is not $top/assets"
else
  echo "cargo-slot: SF_ASSETS=$SF_ASSETS"
fi
exec cargo "$@"
