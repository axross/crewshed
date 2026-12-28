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
identifier=app.axross.crewshed.cli
for directory in "$home/.local" "$root" "$bin"; do
  if [[ -L "$directory" || ( -e "$directory" && ( ! -d "$directory" || ! -O "$directory" || ! -x "$directory" || ! -w "$directory" ) ) ]]; then
    refuse 'Restore real, writable directories at ~/.local, ~/.local/bin and ~/.local/crewshed-cli.'
  fi
done

pin_directory() {
  cd -P "$1" || refuse 'Restore the original installation directories.'
  [[ "$(/bin/pwd -P)" == "$1" && -O . && -w . ]] ||
    refuse 'Restore the original installation directories.'
}

owns_link() {
  [[ -L "$1" ]] && readlink "$1" | cmp -s - <(printf '%s\n' "$root/crewshed")
}

if [[ "$operation" == postinstall ]]; then
  mkdir -p "$bin"
  pin_directory "$bin"
  if ! owns_link crewshed; then
    ln -sh "$root/crewshed" crewshed
  fi
  pin_directory "$root"
  cat SETUP.txt
  exit 0
fi

payload=(crewshed crewshed-core THIRD-PARTY-NOTICES uninstall SETUP.txt)
conflict='Move conflicting files out of ~/.local/crewshed-cli or restore the previous installation.'
marker=''
if pkgutil --volume "$home" --pkg-info "$identifier" >/dev/null 2>&1; then
  marker="$(pkgutil --volume "$home" --files "$identifier" | awk -F/ '$NF ~ /^Receipt-/ {print $NF}')" ||
    refuse 'Restore the Crewshed CLI package receipt first.'
  [[ "$marker" =~ ^Receipt-[0-9a-f]{64}$ ]] || refuse 'Restore the Crewshed CLI package receipt first.'
elif [[ "$operation" == uninstall ]]; then
  refuse 'Restore the Crewshed CLI package receipt first.'
fi

digest() {
  local result
  result="$(shasum -a 256)" || return 1
  printf '%s\n' "${result%% *}"
}

matches_file() {
  [[ ! -L "$1" && -f "$1" && -O "$1" && "$(stat -f %l "$1")" == 1 &&
     "$(digest < "$1")" == "$2" ]]
}

# rename within the pinned directory before the final check. a concurrent
# replacement stays in quarantine, even if another file now occupies its name.
remove_owned() {
  local name="$1" identity="$2" hash="$3" stage entry stage_id
  stage="$(mktemp -d ./.crewshed-removal.XXXXXXXX)"
  entry="$stage/entry"
  stage_id="$(stat -f '%d:%i' "$stage")"
  mv -nh "$name" "$entry" || refuse "Could not move $name into $PWD/$stage. Check both paths."
  (
    cd -P "$stage"
    [[ "$(stat -f '%d:%i' .)" == "$stage_id" ]] || refuse "Restore the staging directory $stage."
    if [[ "$(stat -f '%d:%i' entry)" != "$identity" ]] ||
       { [[ "$hash" == link ]] && ! owns_link entry; } ||
       { [[ "$hash" != link ]] && ! matches_file entry "$hash"; }; then
      refuse "Changed $name preserved at $PWD/entry. Recover it before retrying."
    fi
    unlink entry
  )
  rmdir "$stage"
}

owned=()
identities=()
hashes=()
remember() {
  local identity
  identity="$(stat -f '%d:%i' "$1")"
  matches_file "$1" "$2" || refuse "$conflict"
  owned+=("$1")
  identities+=("$identity")
  hashes+=("$2")
}

# the receipt pins the exact manifest bytes. neither copy can supply paths.
# keep both copies until last so a partial removal can still be verified.
old_marker=false
if [[ -d "$root" ]]; then
  if [[ "$operation" == preinstall ]]; then
    hooks="$(cd -P "$(dirname "$0")" && /bin/pwd -P)"
    incoming="Receipt-$(digest < "$hooks/expected")"
  fi
  pin_directory "$root"
  if [[ "$operation" == preinstall && "$incoming" != "$marker" ]]; then
    [[ ! -L "$incoming" && ! -e "$incoming" ]] || refuse "$conflict"
  fi
  if [[ -n "$marker" && ( -L SHA256SUMS || -e SHA256SUMS || -L "$marker" || -e "$marker" ||
                         ( "$operation" == preinstall && "$incoming" == "$marker" ) ) ]]; then
    manifest=SHA256SUMS
    if [[ ! -L SHA256SUMS && ! -e SHA256SUMS ]]; then
      manifest="$marker"
      if [[ "$operation" == preinstall && ! -L "$marker" && ! -e "$marker" ]]; then
        manifest="$hooks/expected"
      fi
    fi
    [[ ! -L "$manifest" && -f "$manifest" && "$(stat -f %z "$manifest")" -le 1024 ]] || refuse "$conflict"
    exec 3< "$manifest" || refuse "Restore read access to $manifest before retrying."
    records=()
    uninstall_hash=''
    for file in "${payload[@]}"; do
      IFS= read -r line <&3 || refuse "$conflict"
      hash="${line%% *}"
      [[ "$hash" =~ ^[0-9a-f]{64}$ && "$line" == "$hash  $file" ]] || refuse "$conflict"
      records+=("$line")
      if [[ -L "$file" || -e "$file" ]]; then
        if [[ "$file" == uninstall ]]; then
          uninstall_hash="$hash"
        else
          remember "$file" "$hash"
        fi
      fi
    done
    exec 3<&-
    [[ "$(printf '%s\n' "${records[@]}" | digest)" == "${marker#Receipt-}" ]] || refuse "$conflict"
    if [[ -n "$uninstall_hash" ]]; then
      remember uninstall "$uninstall_hash"
    fi
    if [[ -L SHA256SUMS || -e SHA256SUMS ]]; then
      remember SHA256SUMS "${marker#Receipt-}"
    fi
    if [[ -L "$marker" || -e "$marker" ]]; then
      remember "$marker" "${marker#Receipt-}"
      old_marker=true
    fi
  else
    for file in "${payload[@]}" SHA256SUMS; do
      [[ ! -L "$file" && ! -e "$file" ]] || refuse "$conflict"
    done
  fi
elif [[ "$operation" == uninstall ]]; then
  refuse 'Reinstall the package to restore the removal tool.'
fi

if [[ -d "$bin" ]]; then
  (
    pin_directory "$bin"
    if [[ -n "$marker" && -L crewshed ]]; then
      link_id="$(stat -f '%d:%i' crewshed)"
      if owns_link crewshed; then
        if [[ "$operation" == uninstall ]]; then
          remove_owned crewshed "$link_id" link
        fi
        exit 0
      fi
    fi
    if [[ "$operation" == preinstall && ( -L crewshed || -e crewshed ) ]]; then
      refuse 'Move the conflicting ~/.local/bin/crewshed entry aside and retry.'
    fi
  )
fi

if [[ "$operation" == uninstall ]]; then
  for ((i = 0; i < ${#owned[@]}; i++)); do
    remove_owned "${owned[i]}" "${identities[i]}" "${hashes[i]}"
  done
  pkgutil --volume "$home" --forget "$identifier" ||
    refuse 'Reinstall the package and retry removal to clear the receipt.'
elif [[ "$old_marker" == true && "$marker" != "$incoming" ]]; then
  remove_owned "$marker" "${identities[${#owned[@]}-1]}" "${marker#Receipt-}"
fi
