#!/usr/bin/env bash
# writes a release version over the placeholder in the CLI's and the app's
# Cargo.toml and Cargo.lock, in the runner only, so the app executable's product
# version is the release's; refuses unless it is X.Y.Z or X.Y.Z-<prerelease>,
# each file has the version lines it expects, all holding the placeholder, and
# every package of the CLI's workspace takes that workspace's version. uses a
# temporary file, not `sed -i`, for CRLF checkouts. see docs/core/release-artifacts.md.
set -euo pipefail

placeholder="0.0.0-dev"

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "Usage: set-release-version.sh <version> [<repository root>]" >&2
  exit 2
fi
version="$1"
root="${2:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"

number='(0|[1-9][0-9]*)'
release_version="^${number}\.${number}\.${number}(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$"
if [[ ! "$version" =~ $release_version ]]; then
  echo "error: ${version} is not X.Y.Z or X.Y.Z-<prerelease>, with no leading zero and no build metadata" >&2
  exit 1
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/set-release-version.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT

# each function copies its file to <copy> with the version written over the
# lines it selects, and prints how many lines it selected, then the names of the
# values that are not the placeholder, then the names it selected.

# manifest_version <file> <copy>: the version line in the [workspace.package] table.
manifest_version() {
  awk -v version="$version" -v out="$2" -v placeholder="$placeholder" '
    {
      line = $0
      cr = sub(/\r$/, "", line) ? "\r" : ""
    }
    line ~ /^[[:space:]]*\[/ { in_table = (line ~ /^[[:space:]]*\[workspace\.package\][[:space:]]*$/) }
    in_table && line ~ /^[[:space:]]*version[[:space:]]*=/ && match(line, /"[^"]*"/) {
      found++
      value = substr(line, RSTART + 1, RLENGTH - 2)
      if (value != placeholder) wrong = wrong " " value
      sub(/"[^"]*"/, "\"" version "\"", line)
    }
    { printf "%s%s\n", line, cr > out }
    END { print found + 0 "|" wrong "|" }
  ' "$1"
}

# lockfile_version <file> <copy>: the version line of every package without a
# source, which are the workspace's own crates and its path dependencies.
lockfile_version() {
  awk -v version="$version" -v out="$2" -v placeholder="$placeholder" '
    function flush(   i) {
      for (i = 1; i <= count; i++) {
        if (i == version_at && !has_source) {
          found++
          names = names " " name
          if (value != placeholder) wrong = wrong " " name "=" value
          printf "version = \"%s\"%s\n", version, crs[i] > out
        } else {
          printf "%s%s\n", lines[i], crs[i] > out
        }
      }
      count = 0; version_at = 0; has_source = 0; name = ""; value = ""
    }
    {
      line = $0
      cr = sub(/\r$/, "", line) ? "\r" : ""
    }
    line ~ /^\[/ { flush() }
    { count++; lines[count] = line; crs[count] = cr }
    line ~ /^name = "/ { name = substr(line, 9, length(line) - 9) }
    line ~ /^version = "[^"]*"$/ && name != "" && !version_at { version_at = count; value = substr(line, 12, length(line) - 12) }
    line ~ /^source = / { has_source = 1 }
    END { flush(); print found + 0 "|" wrong "|" names }
  ' "$1"
}

failed=0
# check <file> <what> <required names> <command...>
check() {
  local file="$1" what="$2" required="$3" result count wrong names name
  shift 3
  if [[ ! -f "$file" ]]; then
    echo "error: ${file} does not exist" >&2
    failed=1
    return
  fi
  result="$("$@" "$file" "${work}/$(echo "$file" | tr '/' '_')")"
  IFS='|' read -r count wrong names <<<"$result"
  if [[ -z "$required" && "$count" -ne 1 ]]; then
    echo "error: ${file} has ${count} ${what} lines, not exactly one" >&2
    failed=1
  elif [[ -n "$wrong" ]]; then
    echo "error: ${file} holds${wrong} as ${what}, not the placeholder ${placeholder}" >&2
    failed=1
  fi
  for name in $required; do
    if [[ " ${names} " != *" ${name} "* ]]; then
      echo "error: ${file} has no ${what} line for ${name}" >&2
      failed=1
    fi
  done
}

# cli_package <manifest>: the name of the manifest's package and whether it takes the
# workspace's version, as <name>|<0 or 1>; nothing without a [package] table.
cli_package() {
  awk '
    { line = $0; sub(/\r$/, "", line) }
    line ~ /^[[:space:]]*\[/ { in_package = (line ~ /^[[:space:]]*\[package\][[:space:]]*$/) }
    in_package && line ~ /^[[:space:]]*name[[:space:]]*=/ && match(line, /"[^"]*"/) {
      name = substr(line, RSTART + 1, RLENGTH - 2)
    }
    in_package && line ~ /^[[:space:]]*version\.workspace[[:space:]]*=[[:space:]]*true[[:space:]]*$/ { inherits = 1 }
    END { if (name != "") print name "|" inherits + 0 }
  ' "$1"
}

# every Cargo.toml under cli/ is a package of its workspace: each takes the one version
# written here, and cli/Cargo.lock must list it. a manifest that yields no name here is
# refused, not skipped: cargo reads forms of TOML that this does not.
cli_packages=""
while IFS= read -r manifest; do
  IFS='|' read -r name inherits <<<"$(cli_package "$manifest")"
  if [[ -z "$name" ]]; then
    echo "error: ${manifest} names no package: it needs a line '[package]' and, in that table, a name in double quotes" >&2
    failed=1
    continue
  fi
  cli_packages="${cli_packages} ${name}"
  if [[ "$inherits" -ne 1 ]]; then
    echo "error: ${manifest} does not take the workspace's version: its [package] table has no 'version.workspace = true' line" >&2
    failed=1
  fi
done < <(find "${root}/cli" -name target -prune -o -name Cargo.toml -print)
if [[ -z "$cli_packages" ]]; then
  echo "error: ${root}/cli holds no package" >&2
  failed=1
fi

check "${root}/cli/Cargo.toml" "[workspace.package] version" "" manifest_version
check "${root}/cli/Cargo.lock" "path package version" "$cli_packages" lockfile_version
check "${root}/app/Cargo.toml" "[workspace.package] version" "" manifest_version
check "${root}/app/Cargo.lock" "path package version" "marshal-app crewshed-core" lockfile_version
if [[ $failed -ne 0 ]]; then
  exit 1
fi

# cat over the original, not mv, so the files keep their mode and owner.
for file in cli/Cargo.toml cli/Cargo.lock app/Cargo.toml app/Cargo.lock; do
  cat "${work}/$(echo "${root}/${file}" | tr '/' '_')" >"${root}/${file}"
done
echo "Set the CLI's and the app's version to ${version} in cli/ and app/ under ${root}."
