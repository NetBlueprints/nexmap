#!/bin/sh
# Installs one package from /dist on a bare system and starts it: try.sh <kind>
set -eu
# Mirrors are sometimes out of reach for a moment.
again() { "$@" || { sleep 20; "$@"; } || { sleep 60; "$@"; }; }
file="$(ls /dist/*."$1")"
case "$1" in
  deb)
    again apt-get update -qq
    apt-get install -y -qq --no-install-recommends "$file" >/dev/null ;;
  rpm)
    if command -v dnf >/dev/null; then
      again dnf install -y -q --setopt=install_weak_deps=False "$file"
    else
      again zypper -q --non-interactive install --allow-unsigned-rpm --no-recommends "$file"
    fi ;;
  pkg.tar.zst) again pacman -Sy --noconfirm >/dev/null; pacman -U --noconfirm "$file" ;;
  AppImage)
    # Sound comes from the system. Every desktop has it, and a bare container does not.
    if command -v apt-get >/dev/null; then
      again apt-get update -qq
      apt-get install -y -qq --no-install-recommends libasound2t64 libxcb1 >/dev/null
    else
      again dnf install -y -q --setopt=install_weak_deps=False alsa-lib libxcb
    fi
    cp "$file" /tmp/nexmap
    chmod +x /tmp/nexmap
    PATH="/tmp:$PATH"
    APPIMAGE_EXTRACT_AND_RUN=1
    export APPIMAGE_EXTRACT_AND_RUN ;;
esac
nexmap --version
