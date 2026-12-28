#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin

refuse() {
  echo "Crewshed CLI: $1" >&2
  exit 1
}

operation="${0##*/}"
case "$operation" in
  preinstall|postinstall) ;;
  uninstall)
    if [[ $# == 0 ]]; then
      printf 'Removing Crewshed may stop running jobs. Remove it? [y/N] ' >&2
      read -r answer || exit 0
      [[ "$answer" == y || "$answer" == yes ]] || exit 0
    elif [[ $# != 1 || "$1" != --yes ]]; then
      refuse 'Use uninstall or uninstall --yes.'
    fi
    ;;
  *) refuse 'Use the Mac package or its installed uninstall tool.' ;;
esac

[[ "$EUID" != 0 ]] || refuse 'Run as the installing user without sudo.'
for tool in dscacheutil pkgutil shasum; do
  command -v "$tool" >/dev/null || refuse "Restore the missing Mac tool $tool."
done
home="$(dscacheutil -q user -a uid "$EUID" | sed -n 's/^dir: //p')"
[[ "$home" == /* && "$home" != / && -O "$home" && "$(cd -P "$home" && pwd -P)" == "$home" ]] ||
  refuse 'Restore the original home directory before continuing.'
root="$home/.local/crewshed-cli"
bin="$home/.local/bin"
link="$bin/crewshed"
identifier=app.axross.crewshed.cli
for directory in "$home/.local" "$root" "$bin"; do
  if [[ -L "$directory" || ( -e "$directory" && ( ! -d "$directory" || ! -O "$directory" || ! -x "$directory" || ! -w "$directory" ) ) ]]; then
    refuse 'Restore real, writable directories at ~/.local, ~/.local/bin and ~/.local/crewshed-cli.'
  fi
done

owns_link() {
  [[ -L "$link" ]] && readlink "$link" | cmp -s - <(printf '%s\n' "$root/crewshed")
}

if [[ "$operation" == postinstall ]]; then
  if ! owns_link; then
    mkdir -p "$bin"
    ln -sh "$root/crewshed" "$link"
  fi
  cat "$root/SETUP.txt"
  exit 0
fi

payload=(crewshed crewshed-core THIRD-PARTY-NOTICES uninstall SETUP.txt)
conflict='Move conflicting files out of ~/.local/crewshed-cli or restore the previous installation.'
if pkgutil --volume "$home" --pkg-info "$identifier" >/dev/null 2>&1; then
  for file in "${payload[@]}" SHA256SUMS; do
    path="$root/$file"
    [[ ! -L "$path" && -f "$path" && -O "$path" && "$(stat -f %l "$path")" == 1 ]] || refuse "$conflict"
  done
  (cd "$root" && shasum -a 256 "${payload[@]}") | cmp -s - "$root/SHA256SUMS" || refuse "$conflict"
  if [[ "$operation" == uninstall ]]; then
    if owns_link; then
      unlink "$link"
    fi
    for file in "${payload[@]}" SHA256SUMS; do
      unlink "$root/$file"
    done
    rmdir "$root" 2>/dev/null || echo 'Kept the package directory and its remaining files.'
    pkgutil --volume "$home" --forget "$identifier"
    exit 0
  fi
  if owns_link; then
    exit 0
  fi
else
  [[ "$operation" != uninstall ]] || refuse 'Restore the Crewshed CLI package receipt first.'
  for file in "${payload[@]}" SHA256SUMS; do
    [[ ! -L "$root/$file" && ! -e "$root/$file" ]] || refuse "$conflict"
  done
fi
if [[ -L "$link" || -e "$link" ]]; then
  refuse 'Move the conflicting ~/.local/bin/crewshed entry aside and retry.'
fi
