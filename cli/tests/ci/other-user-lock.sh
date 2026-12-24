#!/usr/bin/env bash
# shows that another OS user cannot take the instance lock while this user holds
# it, with a copy of the debug helper run as nobody through sudo: once while the
# helper holds the lock and once while the core does;
# docs/core/foreground-instance.md describes the test. CI runs it on the Linux and macOS
# hosted runners, whose account has passwordless sudo.
set -euo pipefail

usage="usage: other-user-lock.sh <instance-helper> <crewshed-core>"
helper="${1:?$usage}"
core="${2:?$usage}"
held_exit_code=3

# under /tmp, not the runner's temporary directory, so the nobody account can
# reach it on macOS too, where a user's own temporary directory is private. its
# real path, since a socket's directory may not be reached through a link
work_dir="$(cd "$(mktemp -d /tmp/crewshed-other-user.XXXXXX)" && pwd -P)"
holder=""
release() {
  if [ -n "$holder" ]; then
    kill "$holder" 2>/dev/null || true
    wait "$holder" 2>/dev/null || true
    holder=""
  fi
}
cleanup() {
  release
  rm -rf -- "$work_dir"
}
trap cleanup EXIT

chmod 755 "$work_dir"
cp "$helper" "$work_dir/instance-helper"
chmod 755 "$work_dir/instance-helper"

# fails unless nobody is refused the lock of the root $1, which is held.
refuses_nobody() {
  ls -l "$1/.crewshed-instance.lock"
  local status=0 output
  output="$(sudo -n -u nobody "$work_dir/instance-helper" try --root "$1" 2>&1)" \
    || status=$?
  printf '%s\n' "$output"
  if [ "$status" -eq 0 ]; then
    echo "nobody took the lock while it was held." >&2
    exit 1
  fi
  if [ "$status" -ne "$held_exit_code" ]; then
    echo "nobody was refused with exit code $status, not $held_exit_code (held)." >&2
    exit 1
  fi
  grep -q '^refused: the instance lock is held' <<< "$output"
  echo "nobody was refused the held lock and exited $status."
}

# waits up to ten seconds for the holder to be ready, as the command "$@" says.
wait_for() {
  for _ in $(seq 1 100); do
    if "$@"; then
      return 0
    fi
    sleep 0.1
  done
  return 1
}

mkdir "$work_dir/root"
chmod 755 "$work_dir/root"
"$work_dir/instance-helper" hold --root "$work_dir/root" > "$work_dir/holder.out" &
holder=$!
if ! wait_for grep -qx locked "$work_dir/holder.out"; then
  echo "The helper did not take the lock." >&2
  exit 1
fi
refuses_nobody "$work_dir/root"
release

# the core takes the same lock before it opens its channel, so its socket shows
# that it holds it
mkdir "$work_dir/core-root"
chmod 755 "$work_dir/core-root"
"$core" --test-root "$work_dir/core-root" &
holder=$!
if ! wait_for test -S "$work_dir/core-root/channel/control.sock"; then
  echo "The core did not open its channel." >&2
  exit 1
fi
refuses_nobody "$work_dir/core-root"
