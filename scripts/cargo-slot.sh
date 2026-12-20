#!/usr/bin/env bash
# Run cargo in a persistent per-slot target directory (WP0.10, WP0.113).
# Thin wrapper delegating to scripts/cargo_slot.py.
set -euo pipefail

top=$(git rev-parse --show-toplevel)
if command -v python >/dev/null 2>&1; then
  exec python -I "$top/scripts/cargo_slot.py" "$@"
elif command -v python3 >/dev/null 2>&1; then
  exec python3 -I "$top/scripts/cargo_slot.py" "$@"
else
  echo "cargo-slot: neither python nor python3 found on PATH" >&2
  exit 2
fi
