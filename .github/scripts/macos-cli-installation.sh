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
  [[ -L crewshed ]] && readlink crewshed | cmp -s - <(printf '%s\n' "$root/crewshed")
}

if [[ "$operation" == postinstall ]]; then
  mkdir -p "$bin"
  pin_directory "$bin"
  if ! owns_link; then
    ln -sh "$root/crewshed" crewshed
  fi
  pin_directory "$root"
  cat SETUP.txt
  exit 0
fi

payload=(crewshed crewshed-core THIRD-PARTY-NOTICES uninstall SETUP.txt)
conflict='Move conflicting files out of ~/.local/crewshed-cli or restore the previous installation.'
has_receipt=false
if pkgutil --volume "$home" --pkg-info "$identifier" >/dev/null 2>&1; then
  has_receipt=true
elif [[ "$operation" == uninstall ]]; then
  refuse 'Restore the Crewshed CLI package receipt first.'
fi

check_file() {
  [[ ! -L "$1" && -f "$1" && -O "$1" && "$(stat -f %l "$1")" == 1 ]] || refuse "$conflict"
}

# a package can repair a lost manifest only if its own hashes account
# for every surviving file. the installed directory supplies no paths.
if [[ -d "$root" ]]; then
  manifest=SHA256SUMS
  if [[ "$operation" == preinstall ]]; then
    hooks="$(cd -P "$(dirname "$0")" && /bin/pwd -P)"
  fi
  pin_directory "$root"
  if [[ "$operation" == preinstall && ! -L "$manifest" && ! -e "$manifest" ]]; then
    manifest="$hooks/expected"
  fi
  owned=()
  has_uninstaller=false
  if [[ "$has_receipt" == true && ( -L "$manifest" || -e "$manifest" ) ]]; then
    if [[ "$manifest" == SHA256SUMS ]]; then
      check_file "$manifest"
    fi
    [[ "$(stat -f %z "$manifest")" -le 1024 ]] || refuse "$conflict"
    exec 3< "$manifest"
    records=()
    for file in "${payload[@]}"; do
      IFS= read -r line <&3 || refuse "$conflict"
      hash="${line%% *}"
      [[ "$hash" =~ ^[0-9a-f]{64}$ && "$line" == "$hash  $file" ]] || refuse "$conflict"
      records+=("$line")
      if [[ -L "$file" || -e "$file" ]]; then
        check_file "$file"
        [[ "$(shasum -a 256 "$file")" == "$line" ]] || refuse "$conflict"
        if [[ "$file" == uninstall ]]; then
          has_uninstaller=true
        else
          owned+=("$file")
        fi
      fi
    done
    exec 3<&-
    printf '%s\n' "${records[@]}" | cmp -s - "$manifest" || refuse "$conflict"
    if [[ "$has_uninstaller" == true ]]; then
      owned+=(uninstall)
    fi
    owned+=(SHA256SUMS)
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
    if [[ "$has_receipt" == true ]] && owns_link; then
      if [[ "$operation" == uninstall ]]; then
        unlink crewshed
      fi
    elif [[ "$operation" == preinstall && ( -L crewshed || -e crewshed ) ]]; then
      refuse 'Move the conflicting ~/.local/bin/crewshed entry aside and retry.'
    fi
  )
fi

if [[ "$operation" == uninstall ]]; then
  if [[ ${#owned[@]} != 0 ]]; then
    for file in "${owned[@]}"; do
      unlink "$file"
    done
  fi
  pkgutil --volume "$home" --forget "$identifier" ||
    refuse 'Reinstall the package and retry removal to clear the receipt.'
fi
