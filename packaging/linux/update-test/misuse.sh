# Sourced by cases.sh. What a program of the person's could try with the helper that runs as
# the administrator, once it has talked the person into giving the password. So it is run as
# the administrator here, with real lists and packages that are or are not what they should be.
# shellcheck shell=bash

begin "The files that run as the administrator"
start_over
for path in / /usr /usr/libexec /usr/libexec/nexmap "$helper" /usr/share /usr/share/polkit-1 \
  /usr/share/polkit-1/actions "$policy"; do
  # Nobody but root may write there.
  is "$path" "$(stat -c '%u %a' "$path")" "0 [5-7][54][54]"
done
is "the owner of the helper" "$(stat -c '%u:%g %a' "$helper")" "0:0 755"
is "the owner of the policy" "$(stat -c '%u:%g %a' "$policy")" "0:0 644"
is "what the system knows of it" \
  "$(pkaction --action-id xyz.nexmap.NexMap.install-update --verbose | tr -s ' ' | grep -c 'implicit .*: auth_admin$')" 3

# The real thing, as the app has fetched it.
start_over
go
until_said '^ready'
good=$work/good
rm -rf "$good"
cp -r "$downloads" "$good"
press_install
finish >/dev/null
package=$(find "$good" -name "nexmap-*.$kind")

# feed <signature> <list> <package>: what the app sends.
feed() {
  tr -d '\n' <"$1"
  printf '\n%s\n' "$(stat -c %s "$2")"
  cat "$2" "$3"
}
sent() { feed "$good/update.json.sig" "$good/update.json" "$package"; }

# refused <what> <code>: with the stream as its input. Not at the end of a pipe, or what it
# counts would be lost.
refused() {
  "$helper" >"$work/said" 2>&1
  is "$1" "$?" "$2"
  sed 's/^/        /' "$work/said"
  is_as_before
}

begin "Without the password"
start_over
as_person "$helper" >"$work/said" 2>&1 < <(sent)
is "run by the person" "$?" 1
as_person pkexec "$helper" >"$work/said" 2>&1 < <(sent)
is "when nobody can be asked" "$?" 127
is_as_before

begin "Told what to do"
"$helper" --version >"$work/said" 2>&1 < <(sent)
is "with a word" "$?" 1
"$helper" "$package" >"$work/said" 2>&1 < <(sent)
is "with a file" "$?" 1
is_as_before

begin "Something that is not signed"
sed 's/"version": "[^"]*"/"version": "99.0.0"/' "$good/update.json" >"$work/list"
refused "another list" 117 < <(feed "$good/update.json.sig" "$work/list" "$package")
echo "$(head -c 64 /dev/urandom | base64 -w 0)" >"$work/signature"
refused "another signature" 117 < <(feed "$work/signature" "$good/update.json" "$package")
refused "nothing" 117 </dev/null
refused "noise" 117 < <(head -c 100000 /dev/urandom)

begin "Another package"
refused "one of another version" 113 < <(feed "$good/update.json.sig" "$good/update.json" "/dist/newer/packages/nexmap-9.9.9-linux-x86_64.$kind")
cp "$package" "$work/changed"
printf 'x' | dd of="$work/changed" bs=1 seek=5000 conv=notrunc status=none
refused "one that was changed" 113 < <(feed "$good/update.json.sig" "$good/update.json" "$work/changed")
refused "half of it" 113 < <(sent | head -c 3000000)
refused "more than it" 113 < <({ sent; echo more; })

begin "An older one, with its own signature"
start_over
put "/dist/newer/packages/nexmap-9.9.9-linux-x86_64.$kind"
"$helper" >"$work/said" 2>&1 < <(sent)
is "it has nothing to do" "$?" 0
is "the package manager says" "$(recorded)" "9.9.9"
if [[ -f /dist/old/update.json ]]; then
  start_over
  "$helper" >"$work/said" 2>&1 \
    < <(feed /dist/old/update.json.sig /dist/old/update.json "/dist/old/nexmap-$FROM-linux-x86_64.$kind")
  is "it has nothing to do" "$?" 0
  # It is the one from this source that is still there, and not the released one.
  is "the helper is still there" "$(stat -c %u "$helper" 2>/dev/null)" 0
  is_as_before
fi

begin "With an odd environment"
start_over
mkdir -p "$work/evil"
for name in apt-get dpkg dpkg-query dnf zypper rpm pacman getconf; do
  printf '#!/bin/sh\necho %s >>%s/evil/ran\nexit 1\n' "$name" "$work" >"$work/evil/$name"
done
chmod -R a+rx "$work" "$work/evil"
(
  umask 000
  ulimit -f 1000
  cd "$work/evil" || exit
  PATH="$work/evil:$PATH" TMPDIR="$work/evil" APT_CONFIG="$work/evil/apt" HOME="$work/evil" \
    RPM_CONFIGDIR="$work/evil" "$helper" < <(sent)
) >"$work/said" 2>&1
is "it installs all the same" "$?" 0
is "programs from elsewhere" "$(cat "$work/evil/ran" 2>/dev/null)" ""
is "files anybody can change" "$(find /usr /etc /var/lib /var/cache -xdev -newer "$work/evil/apt-get" -type f -perm -002 2>/dev/null | head -3)" ""
is_updated
