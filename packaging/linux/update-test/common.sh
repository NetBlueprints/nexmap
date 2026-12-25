# What cases.sh and window.sh share. $1 is the kind of package.
set -uo pipefail
kind=$1
old=/dist/old/nexmap-$FROM-linux-x86_64.$kind
person_home=$(getent passwd person | cut -d: -f6)
data=$person_home/.local/share/nexmap
failures=0

ok() { echo "  ok    $*"; }
bad() { echo "  WRONG $*"; failures=$((failures + 1)); }
# is <what> <found> <expected pattern>
is() {
  # shellcheck disable=SC2053
  if [[ "$2" == $3 ]]; then ok "$1: $2"; else bad "$1: found '$2', expected '$3'"; fi
}
begin() { echo; echo "== $*"; }

# As the person, with no terminal and nothing of ours in the environment.
as_person() {
  setsid setpriv --reuid=person --regid=person --init-groups env -i HOME="$person_home" USER=person \
    LOGNAME=person SHELL=/bin/bash PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 "$@"
}

recorded() {
  case $kind in
    deb) dpkg-query -W -f '${Status} ${Version}' nexmap 2>/dev/null | sed -n 's/^install ok installed //p' ;;
    rpm) rpm -q --quiet nexmap && rpm -q --qf '%{VERSION}' nexmap ;;
    *) pacman -Q nexmap 2>/dev/null | sed 's/^nexmap //; s/-[0-9]*$//' ;;
  esac
}

# With whatever it needs from the system's own packages.
install_first() {
  case $kind in
    deb) apt-get install -y -qq --no-install-recommends "$1" >/dev/null ;;
    rpm) if command -v zypper >/dev/null; then
        zypper -q --non-interactive install --allow-unsigned-rpm --no-recommends "$1"
      else dnf install -y -q --setopt=install_weak_deps=False "$1"; fi ;;
    *) pacman -U --noconfirm "$1" >/dev/null ;;
  esac
}

# Puts any version in the place of any other, without asking the network.
put() {
  case $kind in
    deb) dpkg -i --force-downgrade "$1" >/dev/null 2>&1 ;;
    rpm) rpm -U --oldpackage --replacepkgs --nosignature "$1" ;;
    *) pacman -U --noconfirm "$1" >/dev/null 2>&1 ;;
  esac
}

remove() {
  case $kind in
    deb) apt-get remove -y -qq nexmap >/dev/null ;;
    rpm) if command -v zypper >/dev/null; then zypper -q --non-interactive remove nexmap
      else dnf remove -y -q nexmap; fi ;;
    *) pacman -R --noconfirm nexmap >/dev/null ;;
  esac
}

# Every file that a package could have left, without what changes by itself.
files() {
  find / -xdev \( -path /proc -o -path /sys -o -path /dev -o -path /run -o -path /tmp -o -path /var \
    -o -path /home -o -path /root -o -path /test -o -path /dist -o -path /out \) -prune -o -print \
    2>/dev/null | grep -v -E '__pycache__|/etc/systemd/\.|/etc/ld.so.cache|/sysimage/' | sort
}
