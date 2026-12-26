#!/bin/sh
# Tries updating a package on another system, started in a container with its own systemd
# and polkit: run.sh <image> <deb|rpm|pkg.tar.zst>
#
# Needs a computer that can be thrown away, as the container may do anything on it.
# $DIST holds what the workflow gathers, and $OUT gets the pictures.
set -eu
image=$1 kind=$2
here="$(cd "$(dirname "$0")" && pwd)"
PASSWORD=not-a-secret
docker run --name prepare -e PASSWORD="$PASSWORD" -v "$here:/test:ro" "$image" sh /test/prepare.sh
docker commit prepare prepared >/dev/null
docker rm prepare >/dev/null
docker run -d --name system --privileged --cgroupns=private --tmpfs /run --tmpfs /tmp:exec \
  -e container=docker -v "$here:/test:ro" -v "$DIST:/dist:ro" -v "$OUT:/out" prepared /sbin/init
for _ in $(seq 60); do
  docker exec system systemctl is-active -q dbus && break
  sleep 1
done
docker exec system systemctl start polkit
failed=0
for script in cases "cases now" window; do
  # shellcheck disable=SC2086
  set -- $script
  docker exec -e PASSWORD="$PASSWORD" -e FROM="$FROM" -e TO="$TO" system \
    bash "/test/$1.sh" "$kind" "${2:-}" || failed=1
done
exit "$failed"
