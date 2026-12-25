#!/bin/sh
# Turns a bare system into one with polkit, a screen in memory and a person: prepare.sh
set -eu
again() { "$@" || { sleep 20; "$@"; } || { sleep 60; "$@"; }; }
if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  again apt-get update -qq
  again apt-get install -y -qq --no-install-recommends systemd systemd-sysv dbus polkitd pkexec \
    python3 python3-gi gir1.2-glib-2.0 iproute2 procps sudo curl ca-certificates \
    xvfb openbox xdotool imagemagick x11-utils mesa-vulkan-drivers libvulkan1 \
    fonts-dejavu-core >/dev/null
  group=sudo
elif command -v dnf >/dev/null; then
  again dnf install -y -q --setopt=install_weak_deps=False systemd dbus polkit python3 \
    python3-gobject-base iproute procps-ng sudo curl passwd shadow-utils util-linux findutils \
    xorg-x11-server-Xvfb openbox xdotool ImageMagick mesa-vulkan-drivers vulkan-loader \
    dejavu-sans-mono-fonts diffutils
  group=wheel
elif command -v zypper >/dev/null; then
  again zypper -q --non-interactive install --no-recommends systemd dbus-1 polkit pkexec python3 \
    python3-gobject iproute2 procps sudo curl shadow util-linux findutils gawk system-group-wheel \
    xorg-x11-server-Xvfb openbox xdotool ImageMagick libvulkan1 libvulkan_lvp \
    dejavu-fonts diffutils
  group=wheel
else
  again pacman -Syu --noconfirm --needed polkit python python-gobject iproute2 procps-ng sudo curl \
    xorg-server-xvfb openbox xdotool imagemagick vulkan-swrast vulkan-icd-loader ttf-dejavu diffutils >/dev/null
  group=wheel
fi
id person >/dev/null 2>&1 || useradd -m -G "$group" -s /bin/bash person
# Some systems ask for the administrator's password and some for the person's.
printf 'person:%s\nroot:%s\n' "$PASSWORD" "$PASSWORD" | chpasswd
