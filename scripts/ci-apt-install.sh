#!/usr/bin/env bash
# WP0.114d: install apt packages on a CI runner without a stalled mirror holding the job for minutes.
#
#     scripts/ci-apt-install.sh <package>...
#
# Measured cause (run 51132196730): the 23 MB package mesa-vulkan-drivers came from the runner's
# default mirror at 45 kB/s (8 min 41 s) in three of ten groups; the index update took 1 s and the
# unpacking 2 s. A slow transfer is not an apt timeout (bytes keep coming), so each attempt gets a
# wall-clock limit instead; apt resumes a partial download. Attempts 1 and 2 use the default
# mirror, attempt 3 the main Ubuntu archive. All three failing is a failed step, never a skip.
set -uo pipefail

LIMIT=${CI_APT_ATTEMPT_SECONDS:-90}
ATTEMPTS=3
APT=(-o Acquire::Retries=3 -o Acquire::http::Timeout=20 -o Acquire::https::Timeout=20)

for attempt in $(seq 1 "$ATTEMPTS"); do
  if [ "$attempt" = "$ATTEMPTS" ]; then
    echo "apt: last attempt: main Ubuntu archive instead of the runner's mirror"
    sudo sed -i 's#://azure\.archive\.ubuntu\.com#://archive.ubuntu.com#g' \
      /etc/apt/apt-mirrors.txt /etc/apt/sources.list /etc/apt/sources.list.d/* 2>/dev/null || true
    LIMIT=$((LIMIT * 4))
  fi
  echo "apt: attempt $attempt of $ATTEMPTS (limit ${LIMIT}s)"
  start=$(date +%s)
  if sudo timeout "$LIMIT" apt-get "${APT[@]}" update &&
    sudo timeout "$LIMIT" apt-get "${APT[@]}" install -y "$@"; then
    echo "apt: done in $(($(date +%s) - start))s"
    for p in "$@"; do dpkg-query -W -f='apt: ${Package} ${Version}\n' "$p"; done
    exit 0
  fi
  echo "apt: attempt $attempt failed after $(($(date +%s) - start))s"
done
echo "apt: every attempt failed" >&2
exit 1
