#!/usr/bin/env bash
# WP0.114d: install apt packages on a CI runner without a stalled mirror holding the job for minutes.
#
#     scripts/ci-apt-install.sh <package>...
#
# Measured cause (run 51132196730): the 23 MB package mesa-vulkan-drivers came from the runner's
# default mirror at 45 kB/s, so the step took 493 to 530 s in three of ten groups; the index update
# took 1 s and the unpacking 2 s. A slow transfer is no apt timeout (bytes keep coming), so the
# download is cut by wall clock and tried again; apt resumes the partial file.
#
# * One budget for everything (CI_APT_TOTAL_SECONDS, 6 minutes): no command runs past it.
# * An attempt first fetches (index and `--download-only`) within CI_APT_ATTEMPT_SECONDS; the last
#   attempt may use what is left of the budget. Only then it installs, from the cache, with the
#   longer CI_APT_INSTALL_SECONDS: cutting dpkg leaves it interrupted, and apt then refuses every
#   later install until `dpkg --configure -a` has run, so that runs before the next attempt.
# * Attempt 2 stays on the runner's mirror: a new connection was enough in 3 of 3 measured stalls
#   (run 51147359254: 25 MB/s at once). From attempt CI_APT_MAIN_FROM on: the main Ubuntu archive.
# * Every attempt failing, or the budget running out, is a failed step, never a skip.
#
# The CI_APT_* variables are there for scripts/tests/test_ci_apt_install.py.
set -uo pipefail

if [ "$#" = 0 ]; then
  echo "usage: scripts/ci-apt-install.sh <package>..." >&2
  exit 2
fi

ATTEMPTS=3
TOTAL=${CI_APT_TOTAL_SECONDS:-360}
FETCH=${CI_APT_ATTEMPT_SECONDS:-60}
INSTALL=${CI_APT_INSTALL_SECONDS:-120}
KILL=${CI_APT_KILL_SECONDS:-5} # a command that ignores TERM gets KILL after this
MAIN_FROM=${CI_APT_MAIN_FROM:-3}
ETC=${CI_APT_ETC:-/etc/apt}
# No pty: dpkg then stays in the process group that `timeout` signals and cannot outlive apt.
APT=(-o Acquire::Retries=3 -o Acquire::http::Timeout=20 -o Acquire::https::Timeout=20 -o Dpkg::Use-Pty=0)

# `timeout -k` alone is not enough: on the runner its KILL reached the command and not the command's
# children (run 51198058185), and a dpkg that lives on keeps apt's lock. `set -m` gives the job a
# process group of its own, and what is left of that group is killed when the command failed.
# shellcheck disable=SC2016
GROUP_TIMEOUT='
  set -m
  timeout -k "$1" "$2" "${@:3}" </dev/null &
  wait $!
  code=$?
  [ "$code" = 0 ] || kill -KILL -- "-$!" 2>/dev/null
  exit "$code"
'

SECONDS=0 # bash counts from here

# until_second <end> <command>...: run as root, cut at <end> or at the end of the budget.
until_second() {
  local end=$1 last=$((TOTAL - KILL)) left
  shift
  [ "$end" -gt "$last" ] && end=$last
  # Read the clock once: `timeout 0` would mean no limit at all.
  left=$((end - SECONDS))
  if [ "$left" -le 0 ]; then
    echo "apt: no time left for: $*"
    return 124
  fi
  sudo bash -c "$GROUP_TIMEOUT" ci-apt "$KILL" "$left" "$@"
}

# The runner's mirror is azure.archive.ubuntu.com on most runners, <region>.ec2.archive.ubuntu.com
# on others (seen in run 51196396302).
use_main_archive() {
  local f changed=0 mirror='://[[:alnum:].-]+\.archive\.ubuntu\.com'
  for f in "$ETC/apt-mirrors.txt" "$ETC/sources.list" "$ETC"/sources.list.d/*; do
    if [ -f "$f" ] && grep -Eq "$mirror" "$f"; then
      if sudo sed -Ei "s#$mirror#://archive.ubuntu.com#g" "$f"; then
        echo "apt: $f now names the main Ubuntu archive"
        changed=1
      else
        echo "apt: could not change $f"
      fi
    fi
  done
  [ "$changed" = 1 ] || echo "apt: no source file changed, the mirror stays the same"
}

interrupted=0
for attempt in $(seq 1 "$ATTEMPTS"); do
  start=$SECONDS
  fetch_end=$((start + FETCH))
  [ "$attempt" = "$ATTEMPTS" ] && fetch_end=$TOTAL
  echo "apt: attempt $attempt of $ATTEMPTS (${start}s of ${TOTAL}s used)"
  [ "$attempt" = "$MAIN_FROM" ] && use_main_archive
  if [ "$interrupted" = 1 ]; then
    echo "apt: the last install failed or was cut, so first dpkg --configure -a"
    until_second $((SECONDS + INSTALL)) dpkg --configure -a && interrupted=0
  fi
  # A failed index fetch is not an error for apt: it then uses the lists of the runner image.
  if until_second "$fetch_end" apt-get "${APT[@]}" update &&
    until_second "$fetch_end" apt-get "${APT[@]}" install -y --download-only "$@"; then
    echo "apt: downloaded in $((SECONDS - start))s"
    if until_second $((SECONDS + INSTALL)) apt-get "${APT[@]}" install -y --no-download "$@"; then
      echo "apt: done, ${SECONDS}s in all"
      for p in "$@"; do dpkg-query -W -f='apt: ${Package} ${Version}\n' "$p"; done
      exit 0
    fi
    interrupted=1
  fi
  echo "apt: attempt $attempt failed after $((SECONDS - start))s"
done
echo "apt: every attempt failed, ${SECONDS}s in all" >&2
exit 1
