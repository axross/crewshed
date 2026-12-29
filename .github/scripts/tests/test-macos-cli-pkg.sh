#!/bin/bash
set -euo pipefail

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

scripts="$(cd "$(dirname "$0")/.." && pwd)"
builder="$scripts/build-macos-cli-pkg.sh"
identifier=app.axross.crewshed.cli
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
first=0.1.0
second=0.2.0
payload_files=(crewshed crewshed-core THIRD-PARTY-NOTICES uninstall SETUP.txt SHA256SUMS)
payload_remedy='Move conflicting files out of ~/.local/crewshed-cli or restore the previous installation.'
link_remedy='Move the conflicting ~/.local/bin/crewshed entry aside and retry.'
redirect_remedy='Restore real, writable directories at ~/.local, ~/.local/bin and ~/.local/crewshed-cli.'

rewrite_manifest() {
  (cd "$1" && shasum -a 256 "${payload_files[@]:0:5}" > SHA256SUMS)
}

for tool in pkgutil xmllint /usr/bin/perl; do
  command -v "$tool" >/dev/null || fail "Missing $tool"
done

# macOS lacks GNU timeout. keep the deadline outside the command so it
# cannot cancel the timer or mistake a timeout for an installer refusal.
run_with_timeout() {
  /usr/bin/perl -MPOSIX=setpgid,WNOHANG -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC,sleep -e '
    use strict;
    use warnings;
    my $deadline = clock_gettime(CLOCK_MONOTONIC) + shift;
    my $pid = fork();
    defined $pid or die "fork: $!";
    if (!$pid) {
      setpgid(0, 0) or die "setpgid: $!";
      exec { $ARGV[0] } @ARGV or die "exec: $!";
    }
    while (1) {
      my $result = waitpid($pid, WNOHANG);
      die "waitpid: $!" if $result < 0;
      exit(($? & 127) ? 128 + ($? & 127) : $? >> 8) if $result == $pid;
      my $remaining = $deadline - clock_gettime(CLOCK_MONOTONIC);
      last if $remaining <= 0;
      sleep($remaining < 0.1 ? $remaining : 0.1);
    }
    kill "KILL", -$pid or kill "KILL", $pid;
    waitpid($pid, 0);
    warn "Command timed out: $ARGV[0]\n";
    exit 124;
  ' -- "$@"
}

run_with_timeout 5 /usr/bin/true
result=0
run_with_timeout 5 /usr/bin/false || result=$?
[[ "$result" == 1 ]] || fail "Lost refusal status: $result"
result=0
run_with_timeout 1 /bin/sleep 5 2> "$work/timeout.log" || result=$?
[[ "$result" == 124 ]] || fail "Expected timeout, got $result"

check_payload() {
  local version="$1" root="$2" input="$work/$1"
  cmp "$input/command" "$root/crewshed"
  cmp "$input/core" "$root/crewshed-core"
  cmp "$input/notices" "$root/THIRD-PARTY-NOTICES"
  cmp "$scripts/macos-cli-installation.sh" "$root/uninstall"
  grep -Fx "export PATH=\"\$HOME/.local/bin:\$PATH\"" "$root/SETUP.txt"
  for file in crewshed crewshed-core uninstall; do
    [[ "$(stat -f %Lp "$root/$file")" == 755 ]] || fail "Wrong executable mode: $file"
  done
  [[ "$(stat -f %Lp "$root/THIRD-PARTY-NOTICES")" == 644 ]] || fail 'Wrong notices mode'
  [[ "$("$root/crewshed")" == "command $version" ]] || fail 'Wrong command'
  [[ "$("$root/crewshed-core")" == "core $version" ]] || fail 'Wrong core'
  (cd "$root" && shasum -a 256 -c SHA256SUMS)
  local digest
  digest="$(shasum -a 256 "$root/SHA256SUMS")"
  cmp "$root/Receipt-${digest%% *}" "$root/SHA256SUMS"
  local markers=("$root"/Receipt-*)
  [[ ${#markers[@]} == 1 ]] || fail 'Expected a single receipt marker'
}

for version in "$first" "$second"; do
  input="$work/$version"
  mkdir "$input"
  printf '#!/bin/bash\nset -euo pipefail\necho "command %s"\n' "$version" > "$input/command"
  printf '#!/bin/bash\nset -euo pipefail\necho "core %s"\n' "$version" > "$input/core"
  echo "Notices for $version" > "$input/notices"
  "$builder" "$version" "$input/command" "$input/core" "$input/notices" "$input.pkg"
  pkgutil --expand-full "$input.pkg" "$input/expanded"
  dist="$input/expanded/Distribution"
  component="$input/expanded/cli.pkg"
  [[ "$(xmllint --xpath 'count(/installer-gui-script/domains[@enable_currentUserHome="true" and @enable_localSystem="false" and @enable_anywhere="false"])' "$dist")" == 1 ]] ||
    fail 'Expected the home domain alone'
  [[ "$(xmllint --xpath "count(/pkg-info[@identifier='$identifier' and @install-location='/.local/crewshed-cli' and @version='$version'])" "$component/PackageInfo")" == 1 ]] ||
    fail 'Wrong component identity, location or version'
  check_payload "$version" "$component/Payload"
  [[ "$(xmllint --xpath 'count(/installer-gui-script/welcome[@file="WELCOME.txt" and @mime-type="text/plain"])' "$dist")" == 1 ]] ||
    fail 'Missing installer welcome screen'
  for remedy in "$payload_remedy" "$link_remedy" "$redirect_remedy"; do
    grep -Fxq "$remedy" "$input/expanded/Resources/WELCOME.txt" || fail "Missing welcome text: $remedy"
  done
  cmp "$component/Scripts/expected" "$component/Payload/SHA256SUMS"
  cmp "$input/expanded/Resources/SETUP.txt" "$component/Payload/SETUP.txt"
  for hook in preinstall postinstall; do
    cmp "$scripts/macos-cli-installation.sh" "$component/Scripts/$hook"
    [[ -x "$component/Scripts/$hook" ]] || fail "Not executable: $hook"
  done
done

reject_build() {
  if "$builder" "$@" "$work/invalid.pkg"; then
    fail 'Accepted invalid inputs'
  fi
  [[ ! -e "$work/invalid.pkg" ]] || fail 'Left an invalid package'
}

input="$work/$first"
for invalid in '' 0.1 00.1.2 0.1.2-beta 0.0.0-dryrun.3 0.1.65536; do
  reject_build "$invalid" "$input/command" "$input/core" "$input/notices"
done
reject_build "$first" "$work/missing" "$input/core" "$input/notices"
reject_build "$first" "$input/command" "$work/missing" "$input/notices"
reject_build "$first" "$input/command" "$input/core" "$work/missing"

check_removed_payload() {
  local folder="$1" file
  for file in "${payload_files[@]}"; do
    [[ ! -e "$folder/$file" && ! -L "$folder/$file" ]] || fail "Left behind $file"
  done
  for file in "$folder"/Receipt-*; do
    [[ ! -e "$file" && ! -L "$file" ]] || fail "Left behind $file"
  done
}

check_preinstall_remedy() {
  local result=0
  run_with_timeout 300 "$1" </dev/null > "$work/preinstall.log" 2>&1 || result=$?
  if [[ "$result" != 1 ]] || ! grep -Fx "Crewshed CLI: $2" "$work/preinstall.log"; then
    tail -40 "$work/preinstall.log" >&2
    fail "Expected preinstall remedy ($2), got status $result"
  fi
}

(
  fixture="$(cd "$work" && /bin/pwd -P)/fixture"
  export fixture
  bin="$fixture/.local/bin"
  root="$fixture/.local/crewshed-cli"
  mkdir -p "$bin" "$root" "$fixture/hooks"
  cat > "$fixture/stand-ins" <<'STUBS'
#!/bin/bash
set -euo pipefail
dscacheutil() {
  printf 'dir: %s\n' "$fixture"
}
pkgutil() {
  [[ "$1" == --volume && "$2" == "$fixture" ]] || exit 2
  case "$3" in
    --pkg-info) test -f "$fixture/receipt" ;;
    --files) cat "$fixture/receipt" ;;
    --forget)
      [[ ! -e "$fixture/fail-forget" ]] || return 1
      /bin/unlink "$fixture/receipt"
      ;;
    *) exit 2 ;;
  esac
}
mv() {
  [[ "$PWD" == "$fixture/.local/bin" || "$PWD" == "$fixture/.local/crewshed-cli" ]] || exit 2
  [[ "$1" == -nh && "$2" != */* && "$3" == ./.crewshed-removal.*/entry ]] || exit 2
  if [[ -e "$fixture/swap" && ! -e "$PWD.saved" ]]; then
    /bin/mv "$PWD" "$PWD.saved"
    ln -s "$fixture/foreign" "$PWD"
  fi
  if [[ -f "$fixture/target" && "$PWD/$2" == "$(cat "$fixture/target")" ]]; then
    /bin/mv "$2" "$fixture/previous"
    /bin/mv "$fixture/replacement" "$2"
    /bin/mv "$@"
    echo newer > "$2"
  else
    /bin/mv "$@"
  fi
}
STUBS
  cp "$component/Scripts/expected" "$fixture/hooks/expected"
  for hook in preinstall postinstall; do
    cat "$fixture/stand-ins" "$component/Scripts/$hook" > "$fixture/hooks/$hook"
  done
  cat "$fixture/stand-ins" "$component/Payload/uninstall" > "$fixture/hooks/uninstall"
  preinstall="$fixture/hooks/preinstall"
  uninstall="$fixture/hooks/uninstall"
  chmod 755 "$preinstall"
  ln -s "$fixture/missing" "$bin/crewshed"
  check_preinstall_remedy "$preinstall" "$link_remedy"
  unlink "$bin/crewshed"
  mv "$root" "$fixture/redirected"
  ln -s "$fixture/redirected" "$root"
  check_preinstall_remedy "$preinstall" "$redirect_remedy"
  unlink "$root"
  mv "$fixture/redirected" "$root"
  cp "$component/Payload/"* "$root/"
  check_preinstall_remedy "$preinstall" "$payload_remedy"
  (cd "$root" && printf '%s\n' Receipt-*) > "$fixture/receipt"
  /bin/bash "$fixture/hooks/postinstall"
  marker="$(cat "$fixture/receipt")"
  for hook in "$preinstall" "$uninstall"; do
    chmod 000 "$root/SHA256SUMS"
    [[ "$EUID" != 0 && ! -r "$root/SHA256SUMS" ]] || fail 'Expected an unreadable manifest'
    if /bin/bash "$hook" --yes 2> "$fixture/error"; then
      fail 'Accepted an unreadable manifest'
    fi
    grep -Fq 'Crewshed CLI: Restore read access' "$fixture/error" || fail 'Missing read access remedy'
    chmod 644 "$root/SHA256SUMS"
    grep -Fxq "$marker" "$fixture/receipt"
    [[ "$(readlink "$bin/crewshed")" == "$root/crewshed" ]] || fail 'Lost command link'
    for file in "${payload_files[@]}" "$marker"; do
      cmp "$component/Payload/$file" "$root/$file"
    done
  done
  echo 'Receipt-invalid' > "$fixture/receipt"
  for hook in "$preinstall" "$uninstall"; do
    if /bin/bash "$hook" --yes; then
      fail 'Accepted invalid receipt evidence'
    fi
    grep -Fxq 'Receipt-invalid' "$fixture/receipt"
    cmp "$component/Payload/crewshed-core" "$root/crewshed-core"
  done
  echo "$marker" > "$fixture/receipt"
  mkdir "$fixture/other-hooks"
  cp "$preinstall" "$fixture/other-hooks/"
  cp "$work/$first/expanded/cli.pkg/Scripts/expected" "$fixture/other-hooks/"
  incoming="$(cd "$work/$first/expanded/cli.pkg/Payload" && printf '%s\n' Receipt-*)"
  echo conflict > "$root/$incoming"
  if /bin/bash "$fixture/other-hooks/preinstall"; then
    fail 'Accepted a foreign receipt marker'
  fi
  grep -Fxq conflict "$root/$incoming"
  cmp "$root/$marker" "$root/SHA256SUMS"
  unlink "$root/$incoming"
  /bin/bash "$fixture/other-hooks/preinstall"
  [[ ! -e "$root/$marker" ]] || fail 'Left obsolete marker'
  /bin/bash "$preinstall"
  mv "$root/SHA256SUMS" "$fixture/missing"
  /bin/bash "$preinstall"
  if /bin/bash "$uninstall" --yes; then
    fail 'Removed surviving files without either manifest'
  fi
  mv "$fixture/missing" "$root/SHA256SUMS"
  cp "$root/SHA256SUMS" "$root/$marker"
  echo foreign > "$root/crewshed-core"
  rewrite_manifest "$root"
  cp "$root/SHA256SUMS" "$root/$marker"
  for hook in "$preinstall" "$uninstall"; do
    if /bin/bash "$hook" --yes; then
      fail 'Accepted rewritten core and manifests'
    fi
    grep -Fx foreign "$root/crewshed-core"
    grep -Fx "$marker" "$fixture/receipt"
    [[ -L "$bin/crewshed" ]] || fail 'Lost link on refusal'
  done
  cp "$component/Payload/"* "$root/"
  for target in "$bin/crewshed" "$root/crewshed-core"; do
    echo "$target" > "$fixture/target"
    if [[ "$target" == "$bin/crewshed" ]]; then
      ln -s "$fixture/other" "$fixture/replacement"
    else
      echo foreign > "$fixture/replacement"
    fi
    if /bin/bash "$uninstall" --yes 2> "$fixture/error"; then
      fail "Removed a replaced entry at $target"
    fi
    grep -Fx newer "$target"
    grep -Fx "$marker" "$fixture/receipt"
    saved=( "${target%/*}"/.crewshed-removal.*/entry )
    grep -F 'preserved at' "$fixture/error"
    if [[ "$target" == "$bin/crewshed" ]]; then
      [[ "$(readlink "${saved[0]}")" == "$fixture/other" ]] || fail 'Lost changed link'
    else
      grep -Fx foreign "${saved[0]}"
    fi
    mv "${saved[0]}" "$fixture/recovered-${target##*/}"
    mv "$fixture/previous" "$target"
    unlink "$fixture/target"
    /bin/bash "$preinstall"
  done
  cp "$component/Payload/"* "$root/"
  /bin/bash "$fixture/hooks/postinstall"
  unlink "$root/crewshed"
  /bin/bash "$preinstall"
  mv "$root/SHA256SUMS" "$fixture/manifest"
  /bin/bash "$preinstall"
  echo unrelated > "$root/crewshed"
  if /bin/bash "$preinstall"; then
    fail 'Accepted a foreign file during repair without a manifest'
  fi
  grep -Fx unrelated "$root/crewshed"
  unlink "$root/crewshed"
  cp "$fixture/manifest" "$root/SHA256SUMS"
  echo 'unexpected path' >> "$root/SHA256SUMS"
  if /bin/bash "$uninstall" --yes; then
    fail 'Accepted an extra manifest record'
  fi
  cmp "$component/Payload/crewshed-core" "$root/crewshed-core"
  mv "$fixture/manifest" "$root/SHA256SUMS"
  touch "$fixture/fail-forget"
  if /bin/bash "$uninstall" --yes; then
    fail 'Ignored failed receipt cleanup'
  fi
  check_removed_payload "$root"
  [[ -f "$fixture/receipt" ]] || fail 'Lost the receipt'
  /bin/bash "$preinstall"
  unlink "$fixture/fail-forget"
  cp "$component/Payload/"* "$root/"
  /bin/bash "$fixture/hooks/postinstall"
  mkdir "$fixture/foreign"
  for file in "${payload_files[@]}"; do
    echo preserved > "$fixture/foreign/$file"
  done
  touch "$fixture/swap"
  /bin/bash "$uninstall" --yes
  [[ -L "$bin" && -L "$root" && ! -L "$bin.saved/crewshed" ]] || fail 'Missed directory swap'
  check_removed_payload "$root.saved"
  for file in "${payload_files[@]}"; do
    grep -Fxq preserved "$fixture/foreign/$file"
  done
  [[ ! -e "$fixture/receipt" ]] || fail 'Left the repaired receipt'
  echo 'Interrupted removal, repair and directory swap cases passed.'
)

# --pkgs silently exits 1 for an empty volume. require the explicit
# missing-receipt diagnostic so an unrelated query failure cannot pass.
check_no_receipt() {
  local volume="$1" output result=0
  output="$(LC_ALL=C pkgutil --volume "$volume" --pkg-info "$identifier" 2>&1)" || result=$?
  if [[ "$result" != 1 || "$output" != "No receipt for '$identifier' found at '$volume'." ]]; then
    fail "Expected no receipt for $identifier, got pkgutil status $result: $output"
  fi
}

check_no_receipt "$work"
for status in 0 1; do
  if (
    pkgutil() { echo 'unexpected result'; return "$status"; }
    check_no_receipt "$work"
  ) 2> "$work/receipt-error"; then
    fail "Accepted an ambiguous receipt query with status $status"
  fi
  grep -Fq "pkgutil status $status: unexpected result" "$work/receipt-error"
done

# the installer logs the failed script and package together, without hook stderr.
preinstall_failed() {
  grep -F 'Domain=PKInstallErrorDomain Code=112 ' |
    grep -F 'NSFilePath=./preinstall,' |
    grep -F "PKInstallPackageIdentifier=$identifier," >/dev/null
}

failure="Domain=PKInstallErrorDomain Code=112 UserInfo={NSFilePath=./preinstall, PKInstallPackageIdentifier=$identifier, ...}"
preinstall_failed <<< "$failure" || fail 'Missed a preinstall error'
for other in "${failure/preinstall/postinstall}" "${failure/112/101}" "${failure/$identifier/other}"; do
  if preinstall_failed <<< "$other"; then
    fail "Accepted an unrelated installer error: $other"
  fi
done

if [[ $# == 0 ]]; then
  echo 'Package inspection passed. No installation requested.'
  exit 0
fi
[[ $# == 1 && "$1" == --install-on-hosted-mac && "${GITHUB_ACTIONS:-}" == true &&
   "${RUNNER_ENVIRONMENT:-}" == github-hosted && "${RUNNER_OS:-}" == macOS &&
   "${GITHUB_EVENT_NAME:-}" == pull_request && "$EUID" != 0 ]] ||
  fail 'Installation tests require a disposable GitHub-hosted Mac pull request job.'
[[ -x /usr/sbin/installer ]] || fail 'Missing /usr/sbin/installer'

root="$HOME/.local/crewshed-cli"
link="$HOME/.local/bin/crewshed"
receipt() {
  pkgutil --volume "$HOME" --pkg-info "$identifier"
}

check_absent() {
  for path in "$@"; do
    [[ ! -L "$path" && ! -e "$path" ]] || fail "Unexpected entry: $path"
  done
}

check_no_receipt "$HOME"
[[ ! -L "$HOME/.local" && ! -L "$HOME/.local/bin" ]] || fail 'Redirected fixture parent'
check_absent "$link" "$root"
mkdir -p "$HOME/.local/bin" "$root"
echo preserved > "$work/sentinel"
cp "$work/sentinel" "$root/user-data"
marshal="$HOME/.local/Marshal"
check_absent "$marshal"
cp "$work/sentinel" "$marshal"

shell_state() {
  for file in .profile .bash_profile .bashrc .zshenv .zprofile .zshrc .zlogin; do
    if [[ -e "$HOME/$file" || -L "$HOME/$file" ]]; then
      shasum -a 256 "$HOME/$file"
    fi
  done
}
shell_state > "$work/profiles"

check_preserved() {
  shell_state > "$work/current"
  cmp "$work/profiles" "$work/current"
  cmp "$work/sentinel" "$marshal"
  cmp "$work/sentinel" "$root/user-data"
}

install_pkg() {
  echo "Running Installer for $1"
  run_with_timeout 300 /usr/sbin/installer -dumplog -pkg "$work/$1.pkg" \
    -target CurrentUserHomeDirectory </dev/null > "$work/installer.log" 2>&1
}

reject_install() {
  local result=0
  echo "Checking the packaged preinstall remedy for $1"
  check_preinstall_remedy "$work/$1/expanded/cli.pkg/Scripts/preinstall" "$2"
  install_pkg "$1" || result=$?
  if [[ "$result" != 1 ]] || ! preinstall_failed < "$work/installer.log"; then
    tail -40 "$work/installer.log" >&2
    fail "Expected Installer to reject $identifier in preinstall, got status $result"
  fi
  if [[ "$1" == "$second" ]]; then
    receipt | cmp - "$work/receipt" || fail 'Refusal changed the previous receipt'
  fi
}

check_installation() {
  echo "Checking installed bytes, command link and receipt for $1"
  check_payload "$1" "$root"
  [[ -L "$link" && "$link" -ef "$root/crewshed" ]] || fail 'Wrong command link'
  [[ "$("$link")" == "command $1" ]] || fail 'Link launches the wrong command'
  receipt | grep -Fx "version: $1" || fail "Wrong receipt version for $1"
  local markers=("$root"/Receipt-*)
  pkgutil --volume "$HOME" --files "$identifier" | awk -F/ '{print $NF}' |
    grep -Fx "${markers[0]##*/}" || fail "Missing receipt marker for $1"
  check_preserved
}

cp "$work/sentinel" "$root/crewshed-core"
reject_install "$first" "$payload_remedy"
cmp "$work/sentinel" "$root/crewshed-core"
check_absent "$root/crewshed" "$link"
check_no_receipt "$HOME"
unlink "$root/crewshed-core"
ln -s "$work/nonexistent" "$link"
reject_install "$first" "$link_remedy"
[[ "$(readlink "$link")" == "$work/nonexistent" ]] || fail 'Replaced foreign link'
check_absent "$root/crewshed" "$root/crewshed-core"
check_no_receipt "$HOME"
check_preserved
unlink "$link"

install_pkg "$first" || { tail -40 "$work/installer.log"; fail 'Installation failed'; }
check_installation "$first"
receipt > "$work/receipt"
mv "$link" "$work/old-link"
cp "$work/sentinel" "$link"
reject_install "$second" "$link_remedy"
cmp "$work/sentinel" "$link"
unlink "$link"
mv "$work/old-link" "$link"
check_installation "$first"

mv "$root/crewshed-core" "$work/old-core"
cp "$work/sentinel" "$root/crewshed-core"
reject_install "$second" "$payload_remedy"
cmp "$work/sentinel" "$root/crewshed-core"
cp "$root/SHA256SUMS" "$work/original-manifest"
rewrite_manifest "$root"
reject_install "$second" "$payload_remedy"
if "$root/uninstall" --yes; then
  fail 'Removed a foreign core with a rewritten manifest'
fi
cmp "$work/sentinel" "$root/crewshed-core"
receipt | cmp - "$work/receipt"
mv "$work/original-manifest" "$root/SHA256SUMS"
mv "$work/old-core" "$root/crewshed-core"
check_installation "$first"

mv "$root" "$work/redirected"
ln -s "$work/redirected" "$root"
reject_install "$second" "$redirect_remedy"
if "$work/redirected/uninstall" --yes; then
  fail 'Removed through a redirected directory'
fi
[[ -L "$root" ]] || fail 'Changed the redirect'
unlink "$root"
mv "$work/redirected" "$root"
check_installation "$first"
receipt | cmp - "$work/receipt"

install_pkg "$second" || { tail -40 "$work/installer.log"; fail 'Upgrade failed'; }
check_installation "$second"
"$root/uninstall" <<< no
check_installation "$second"
"$root/uninstall" <<< yes
check_absent "$link"
check_removed_payload "$root"
check_no_receipt "$HOME"
check_preserved

install_pkg "$second" || { tail -40 "$work/installer.log"; fail 'Reinstall failed'; }
check_installation "$second"
unlink "$root/crewshed-core"
unlink "$root/SHA256SUMS"
install_pkg "$second" || { tail -40 "$work/installer.log"; fail 'Repair failed'; }
check_installation "$second"
unlink "$link"
ln -s "$marshal" "$link"
"$root/uninstall" --yes </dev/null
[[ "$(readlink "$link")" == "$marshal" ]] || fail 'Removed a changed link'
check_removed_payload "$root"
check_no_receipt "$HOME"
check_preserved
echo 'All hosted installation cases passed.'
