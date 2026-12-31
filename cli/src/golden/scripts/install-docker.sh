#!/usr/bin/env bash
# writes the apt source on standard input to the path $1, creates the docker group
# with the id $3, writes docker's configuration, with its default bridge at the
# address $5, to the path $4, installs the packages in the arguments after $5 (each
# name=version) at those versions and holds them, then adds the user $2 to the
# group. the id is fixed because the runner image's docker group has it.
set -euo pipefail

sources=$1
guest_user=$2
docker_gid=$3
daemon_config=$4
bridge_address=$5
shift 5
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_SUSPEND=1
apt_options=(
  -o DPkg::Lock::Timeout=600
  -o Acquire::Retries=3
  -o Dpkg::Options::=--force-confdef
  -o Dpkg::Options::=--force-confold
)

staging=
trap 'rm -f "$staging"' EXIT
install_file() {
  staging=$(mktemp "$1.XXXXXX")
  cat >"$staging"
  test -s "$staging"
  chmod 0644 "$staging"
  mv -f "$staging" "$1"
}

install_file "$sources"

if ! getent group docker >/dev/null; then
  groupadd --system --gid "$docker_gid" docker
fi
docker_group=$(getent group docker)
if [ "${docker_group#docker:x:"$docker_gid":}" = "$docker_group" ]; then
  echo "error: the docker group is not $docker_gid: $docker_group" >&2
  exit 1
fi

# in place before the install, so docker's first start creates its bridge there
install -d -m 0755 "${daemon_config%/*}"
install_file "$daemon_config" <<<"{ \"bip\": \"$bridge_address\" }"

apt-get "${apt_options[@]}" update
apt-get "${apt_options[@]}" --yes --no-install-recommends install "$@"
for spec in "$@"; do
  apt-mark hold "${spec%%=*}"
done
for spec in "$@"; do
  installed=$(dpkg-query --show --showformat='${Version}' "${spec%%=*}")
  if [ "$installed" != "${spec#*=}" ]; then
    echo "error: ${spec%%=*} is at $installed, not ${spec#*=}" >&2
    exit 1
  fi
done
usermod --append --groups docker "$guest_user"
