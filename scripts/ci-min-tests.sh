#!/usr/bin/env bash
# Pass the output of `cargo test` through and fail when fewer than N tests passed (WP0.114f).
#
#     cargo test -p sf_x -- --skip foo_ | bash scripts/ci-min-tests.sh 100
#
# A name filter (`-- foo_`, `-- --skip foo_`) that matches nothing makes libtest print
# `0 passed` and exit 0, so a typo would leave a green job that tests nothing. N is a floor, about half
# of what the step runs, not an exact count. The test steps use `shell: bash`, which sets pipefail, so a
# failed cargo run fails the step as well. Output is passed through line by line, unchanged:
# `scripts/ci_times.py` reads the log as before.
set -u
min=${1:-}
case "$min" in
  '' | *[!0-9]* | 0)
    echo "usage: cargo test ... | bash scripts/ci-min-tests.sh N   (N a number, 1 or more)" >&2
    exit 2
    ;;
esac
awk -v min="$min" '
  { print; fflush() }
  /^test result: / { for (i = 2; i <= NF; i++) if ($i == "passed;") n += $(i - 1) }
  END {
    if (n < min) {
      printf "ci-min-tests: %d test(s) passed, at least %d expected: the name filter matched too few tests\n", n, min | "cat 1>&2"
      exit 1
    }
  }'
