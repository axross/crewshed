#!/bin/bash
set -euo pipefail

if [[ $# != 5 ]]; then
  echo "Usage: build-macos-cli-pkg.sh VERSION COMMAND CORE NOTICES OUTPUT.pkg" >&2
  exit 2
fi

export PATH=/usr/bin:/bin:/usr/sbin:/sbin
for tool in pkgbuild productbuild shasum; do
  command -v "$tool" >/dev/null || { echo "Missing Mac tool: $tool" >&2; exit 1; }
done

scripts="$(cd "$(dirname "$0")" && pwd)"
version="$(bash "$scripts/installer-version.sh" "$1")"
if [[ "$version" != "$1" ]]; then
  echo "Use an X.Y.Z version for the Mac package." >&2
  exit 1
fi
for input in "$2" "$3" "$4"; do
  if [[ ! -f "$input" || -L "$input" || ! -s "$input" ]]; then
    echo "Supply regular, nonempty command, core and notices files." >&2
    exit 1
  fi
done
output="$5"
if [[ "$output" != *.pkg || -e "$output" || -L "$output" ]]; then
  echo "Choose a new .pkg output path." >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
mkdir "$root" "$work/hooks" "$work/resources"
install -m 755 -- "$2" "$root/crewshed"
install -m 755 -- "$3" "$root/crewshed-core"
install -m 644 -- "$4" "$root/THIRD-PARTY-NOTICES"
for path in "$root/uninstall" "$work/hooks/preinstall" "$work/hooks/postinstall"; do
  install -m 755 "$scripts/macos-cli-installation.sh" "$path"
done
cat > "$work/resources/WELCOME.txt" <<'WELCOME'
Crewshed CLI installs in your home directory. Run the installer without sudo.

If Installer reports a package script error, back up your files and check these locations before retrying.

Move the conflicting ~/.local/bin/crewshed entry aside and retry.
Move conflicting files out of ~/.local/crewshed-cli or restore the previous installation.
Restore real, writable directories at ~/.local, ~/.local/bin and ~/.local/crewshed-cli.
You must own these directories. Symbolic links redirect the installation and are refused.
WELCOME
cat > "$root/SETUP.txt" <<'SETUP'
Run ~/.local/bin/crewshed to use the command.
To use crewshed by name, run this in your shell or add it to your shell profile.
export PATH="$HOME/.local/bin:$PATH"

To remove the package, run ~/.local/crewshed-cli/uninstall.
Use --yes only if you accept the risk of stopping running jobs.
SETUP
(
  cd "$root"
  shasum -a 256 crewshed crewshed-core THIRD-PARTY-NOTICES uninstall SETUP.txt > SHA256SUMS
  # Installer records this name in its receipt, independently of the installed files.
  digest="$(shasum -a 256 SHA256SUMS)"
  cp SHA256SUMS "Receipt-${digest%% *}"
)
cp "$root/SETUP.txt" "$work/resources/SETUP.txt"
cp "$root/SHA256SUMS" "$work/hooks/expected"

identifier=app.axross.crewshed.cli
pkgbuild --root "$root" --install-location /.local/crewshed-cli \
  --identifier "$identifier" --version "$version" --scripts "$work/hooks" "$work/cli.pkg"
cat > "$work/Distribution" <<XML
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>Crewshed CLI</title>
  <domains enable_currentUserHome="true" enable_localSystem="false" enable_anywhere="false"/>
  <options customize="never" require-scripts="false" hostArchitectures="arm64"/>
  <welcome file="WELCOME.txt" mime-type="text/plain"/>
  <conclusion file="SETUP.txt" mime-type="text/plain"/>
  <choices-outline><line choice="cli"/></choices-outline>
  <choice id="cli" visible="false"><pkg-ref id="$identifier"/></choice>
  <pkg-ref id="$identifier" version="$version" auth="none">#cli.pkg</pkg-ref>
</installer-gui-script>
XML
productbuild --distribution "$work/Distribution" --package-path "$work" \
  --resources "$work/resources" "$work/Crewshed.pkg"
mv -n "$work/Crewshed.pkg" "$output"
[[ ! -e "$work/Crewshed.pkg" ]]
cat "$root/SETUP.txt"
