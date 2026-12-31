#!/bin/bash
# Updates a package in every way that can go right or wrong: cases.sh <kind> [now]
#
# The released package is installed, and its program replaced by examples/update.rs, which
# takes the same steps as the window. Everything after that is real: the release page, the
# signature, polkit, the password and the package tools.
#
# With "now" the package to begin with is one of the same version made from this source. It
# brings along the helper that installs updates, and the words the system asks with.
# shellcheck source=packaging/linux/update-test/common.sh
. "$(dirname "$0")/common.sh"
way=${2:-before}
if [[ $way == now ]]; then old=/dist/now/packages/nexmap-$FROM-linux-x86_64.$kind; fi
helper=/usr/libexec/nexmap/install-update
policy=/usr/share/polkit-1/actions/xyz.nexmap.NexMap.policy
work=/tmp/work-$way
downloads=$data/updates
mkdir -p "$work"

# The released version, with the stand-in for its window.
start_over() {
  # What an earlier case has opened.
  pkill -x nexmap
  rm -rf "$downloads"
  put "$old"
  install -m755 /dist/driver "$work/driver"
  mv "$work/driver" /usr/bin/nexmap
  : >"$work/log"
  : >"$work/agent"
  rm -f "$work/go" "$work/gate"
}

# go [name=value...]: begins an update, which stops before it installs.
go() {
  mkfifo "$work/gate"
  as_person NEXMAP_TEST_FROM="$FROM" "$@" /usr/bin/nexmap go "$downloads" \
    <"$work/gate" >"$work/log" 2>&1 &
  # Held open, or the stand-in would go on by itself.
  exec 7>"$work/gate"
  app=
  for _ in $(seq 50); do
    app=$(sed -n 's/^process //p' "$work/log")
    [[ -n "$app" ]] && break
    sleep 0.1
  done
}

# until_said <words> [seconds]
until_said() {
  for _ in $(seq $((${2:-120} * 5))); do
    grep -q -E "$1" "$work/log" && return
    kill -0 "$app" 2>/dev/null || break
    sleep 0.2
  done
  grep -q -E "$1" "$work/log"
}

agent() {
  as_person /usr/bin/python3 /test/agent.py "$1" "$app" "${@:2}" >"$work/agent" 2>&1 &
  sleep 2
}

press_install() { echo >&7; }

finish() {
  for _ in $(seq "${1:-240}"); do kill -0 "$app" 2>/dev/null || break; sleep 1; done
  if kill -0 "$app" 2>/dev/null; then bad "it still had not finished after ${1:-240} seconds"; kill "$app"; fi
  exec 7>&-
  pkill -f /test/agent.py
  sed 's/^/        /' "$work/log" "$work/agent"
}

last() { grep -E '^(installed|by hand|error|newest)' "$work/log" | tail -1; }
program() { as_person NEXMAP_TEST_FROM="$FROM" /usr/bin/nexmap --version 2>/dev/null; }
left_over() { find /var/tmp -maxdepth 1 -name 'nexmap.*' | wc -l; }
is_updated() {
  is "the package manager says" "$(recorded)" "$TO"
  is "the program says" "$(program)" "NexMap $TO"
  is "copies left in /var/tmp" "$(left_over)" 0
}
is_as_before() {
  is "the package manager says" "$(recorded)" "$FROM"
  is "copies left in /var/tmp" "$(left_over)" 0
}

begin "Install $FROM"
files >"$work/files-before"
if install_first "$old"; then ok "installed"; else bad "could not be installed"; fi
is "the package manager says" "$(recorded)" "$FROM"
is "the program says" "$(program)" "NexMap $FROM"
mkdir -p "$data" "$person_home/Documents/NexMap"
echo "a project" >"$person_home/Documents/NexMap/Office.nexmap"
chown -R person:person "$person_home"
person_files() { find "$person_home/Documents" -type f -exec sha256sum {} +; }
person_files >"$work/person-before"

begin "Update with the right password"
start_over
go
if until_said '^ready'; then ok "downloaded and checked"; else bad "no download"; fi
agent answer person "$PASSWORD"
press_install
finish
is "it ends with" "$(last)" "installed"
is "the person was asked" "$(grep -c asked: "$work/agent")" 1
if [[ $way == now ]]; then
  is "it was asked in our words" "$(grep -c 'NexMap wants to install its new version' "$work/agent")" 1
fi
is_updated

if [[ $way == now ]]; then
  # shellcheck source=packaging/linux/update-test/misuse.sh
  . "$(dirname "$0")/misuse.sh"
  for gone in "$helper" "$policy"; do
    begin "Without $gone"
    start_over
    mv "$gone" "$work/gone"
    sleep 2
    go
    until_said '^ready'
    agent answer person "$PASSWORD"
    press_install
    finish
    is "it ends with" "$(last)" "installed"
    is "it was asked the way it was before" "$(grep -c '/bin/sh' "$work/agent")" 1
    is_updated
  done
fi

begin "The person closes the question"
start_over
go
until_said '^ready'
agent refuse
press_install
finish
is "it ends with" "$(last)" "error The installation was not allowed, so nothing was changed."
is_as_before

begin "The wrong password"
start_over
go
until_said '^ready'
agent answer person "wrong$PASSWORD"
press_install
finish
is "it ends with" "$(last)" "by hand *"
is_as_before

begin "Nobody can ask for a password"
start_over
go
until_said '^ready'
press_install
finish
is "it ends with" "$(last)" "by hand *"
is_as_before
command=$(sed -n 's/^command sudo //p' "$work/log")
echo "        # $command"
if (cd / && env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin bash -c "$command") >"$work/typed" 2>&1; then
  ok "the command works"
else
  bad "the command failed"; tail -5 "$work/typed"
fi
is_updated

begin "There is no pkexec"
start_over
mv /usr/bin/pkexec /usr/bin/pkexec.away
go
until_said '^ready'
press_install
finish
mv /usr/bin/pkexec.away /usr/bin/pkexec
is "it ends with" "$(last)" "by hand *"
is_as_before

# lock_for <seconds>: another program is installing something.
lock_for() {
  case $kind in
    deb) setsid python3 - "$1" <<'PY' &
import fcntl, sys, time
held = open("/var/lib/dpkg/lock-frontend", "w")
fcntl.lockf(held, fcntl.LOCK_EX)
time.sleep(float(sys.argv[1]))
PY
      ;;
    rpm) if command -v zypper >/dev/null; then
        # It keeps the lock while it waits for an answer.
        (sleep "$1" | setsid zypper shell >/dev/null 2>&1) &
      else
        # Installing this takes as long as the file says.
        echo "$1" >/tmp/slow
        rpm -e --quiet slow 2>/dev/null
        setsid dnf install -y -q /dist/newer/packages/slow.rpm >/dev/null 2>&1 &
      fi ;;
    *) (touch /var/lib/pacman/db.lck; sleep "$1"; rm -f /var/lib/pacman/db.lck) & ;;
  esac
  locker=$!
  sleep 3
}

begin "The package manager is busy for a moment"
start_over
go
until_said '^ready'
agent answer person "$PASSWORD"
lock_for 25
press_install
finish
wait "$locker"
is "it ends with" "$(last)" "installed"
is_updated

begin "The package manager stays busy"
start_over
go
until_said '^ready'
agent answer person "$PASSWORD"
lock_for 150
press_install
finish 200
if command -v dnf >/dev/null; then
  # It waits by itself, for as long as it takes.
  is "it ends with" "$(last)" "installed"
  is_updated
else
  is "it ends with" "$(last)" "error Another program is installing*"
  is_as_before
fi
wait "$locker"

if command -v dnf >/dev/null; then
  begin "Something that is not dnf uses rpm"
  start_over
  go
  until_said '^ready'
  agent answer person "$PASSWORD"
  setsid python3 - "$(rpm --eval '%{_dbpath}')/.rpm.lock" <<'PY' &
import fcntl, sys, time
held = open(sys.argv[1], "w")
fcntl.lockf(held, fcntl.LOCK_EX)
time.sleep(25)
PY
  sleep 1
  press_install
  finish
  is "it ends with" "$(last)" "installed"
  is_updated
fi

begin "The network goes away halfway"
route=$(ip route show default | head -1)
if [[ -f /.dockerenv && -n "$route" ]]; then
  start_over
  go NEXMAP_TEST_SLOW=1
  until_said '^begins'
  sleep 2
  # shellcheck disable=SC2086
  ip route del $route
  finish 90
  # shellcheck disable=SC2086
  ip route add $route
  is "it ends with" "$(last)" "error *"
  is "part of the download is kept" "$(find "$downloads" -name '*.part' -size +0 | wc -l)" 1
  is_as_before
  rm -f "$work/gate"
  go
  until_said '^ready'
  is "it carries on" "$(sed -n 's/^begins at //p' "$work/log")" "[1-9]*"
  agent answer person "$PASSWORD"
  press_install
  finish
  is "it ends with" "$(last)" "installed"
  is_updated
else
  echo "  not tried here"
fi

begin "No room for the download"
start_over
as_person mkdir -p "$downloads"
mount -t tmpfs -o size=4m,uid="$(id -u person)",mode=700 none "$downloads"
go
finish
umount "$downloads"
is "it ends with" "$(last)" "error The disk is full.*"
is_as_before

begin "No room for the administrator's copy"
start_over
go
until_said '^ready'
agent answer person "$PASSWORD"
mount -t tmpfs -o size=4m,mode=1777 none /var/tmp
press_install
finish
is "copies left in /var/tmp" "$(left_over)" 0
umount /var/tmp
is "it ends with" "$(last)" "error The disk is full.*"
is_as_before

# Changes the one byte at a place to another, whatever it was. A fixed one can be there already.
damage() {
  local was
  was=$(dd if="$1" bs=1 skip="$2" count=1 2>/dev/null | od -An -tu1 | tr -d ' ')
  printf "\\$(printf %03o $((was ^ 1)))" | dd of="$1" bs=1 seek="$2" conv=notrunc 2>/dev/null
}

begin "A damaged download"
start_over
go
until_said '^ready'
file=$(sed -n 's/^ready //p' "$work/log")
damage "$file" 5000
agent answer person "$PASSWORD"
press_install
finish
is "it ends with" "$(last)" "error The download was damaged*"
is "the person was asked" "$(grep -c asked: "$work/agent")" 0
is_as_before

begin "Changed while the password is asked for"
start_over
go
until_said '^ready'
file=$(sed -n 's/^ready //p' "$work/log")
agent answer person "$PASSWORD" "$work/go"
press_install
for _ in $(seq 100); do grep -q asked: "$work/agent" && break; sleep 0.2; done
# Far enough in that none of it has been handed on yet.
damage "$file" 5000000
touch "$work/go"
finish
is "it ends with" "$(last)" "error The download was damaged*"
is_as_before

begin "Updated outside the app in the meantime"
start_over
go
until_said '^ready'
put "$(sed -n 's/^ready //p' "$work/log")"
agent answer person "$PASSWORD"
press_install
finish
is "it ends with" "$(last)" "installed"
is_updated

begin "A newer version than that is there"
start_over
go
until_said '^ready'
put "/dist/newer/packages/nexmap-9.9.9-linux-x86_64.$kind"
agent answer person "$PASSWORD"
press_install
finish
is "it ends with" "$(last)" "installed"
is "the person was asked" "$(grep -c asked: "$work/agent")" 0
is "the package manager says" "$(recorded)" "9.9.9"

begin "Projects"
if person_files | diff "$work/person-before" -; then ok "are as they were"; else bad "were changed"; fi

begin "Remove it after an update"
start_over
go
until_said '^ready'
agent answer person "$PASSWORD"
press_install
finish
is_updated
pkill -x nexmap
# The list of file types goes by whole seconds to see whether anything has changed, so a
# package that goes within the second it came leaves its type behind.
sleep 3
if remove; then ok "removed"; else bad "could not be removed"; fi
is "the package manager says" "$(recorded)" ""
left=$(files | grep -i nexmap)
is "files of the app that are left" "$left" ""

begin "Remove a package made from this source"
# Older ones left a few empty folders on systems that have no icons at all.
rmdir -p /usr/share/icons/hicolor/scalable/apps 2>/dev/null
# Fedora took away what NexMap needed together with it, and rpm fetches nothing by itself.
if command -v dnf >/dev/null; then dnf install -y -q desktop-file-utils >/dev/null 2>&1; fi
put "/dist/newer/packages/nexmap-9.9.9-linux-x86_64.$kind"
is "the package manager says" "$(recorded)" "9.9.9"
sleep 3
if remove; then ok "removed"; else bad "could not be removed"; fi
# What it needed stays, and belongs to other packages. Those of desktop-file-utils keep lists they
# write themselves, which no package owns, and openSUSE has a service that writes them.
belongs() {
  case $1 in
    */share/applications/mimeinfo.cache | */share/applications/intent.cache) return 0 ;;
    /etc/systemd/system/*/update-desktop-database.service) return 0 ;;
  esac
  case $kind in
    deb) dpkg-query -S "$1" ;;
    rpm) rpm -qf "$1" ;;
    *) pacman -Qo "$1" ;;
  esac >/dev/null 2>&1
}
while read -r path; do
  belongs "$path" || bad "left behind: $path"
done < <(files | comm -13 "$work/files-before" -)
if person_files | diff "$work/person-before" -; then ok "projects stay"; else bad "projects were changed"; fi

echo
echo "$failures wrong"
exit "$((failures > 0))"
