#!/bin/bash
# Updates the app in every way that can go right or wrong.
#
# The released app is put in place, and its program replaced by examples/update.rs, which
# takes the same steps as the window. Everything after that is real: the release page, the
# signature, the disk image, and what is opened at the end.
# shellcheck source=packaging/macos/update-test/common.sh
. "$(dirname "$0")/common.sh"
mkfifo "$work/gate" 2>/dev/null

# start_over [folder]
start_over() {
  close_all
  rm -rf "$downloads"
  app="${1:-/Applications}/NexMap.app"
  put "$FROM" "${1:-/Applications}"
  cp "$app/$inside" "$work/released"
  cp "$DIST/driver" "$work/driver" && mv "$work/driver" "$app/$inside"
}
# go [name=value ...]: begins an update, which stops before it installs.
go() {
  : >"$work/log"
  env NEXMAP_TEST_FROM="$FROM" "$@" "$app/$inside" go "${folder:-$downloads}" <"$work/gate" >"$work/log" 2>&1 &
  going=$!
  exec 7>"$work/gate"
}
# until_said <words>
until_said() {
  for _ in $(seq 900); do
    grep -qE "$1" "$work/log" && return
    kill -0 "$going" 2>/dev/null || break
    sleep 0.2
  done
  grep -qE "$1" "$work/log"
}
press_install() { echo >&7; }
finish() {
  for _ in $(seq "${1:-120}"); do kill -0 "$going" 2>/dev/null || break; sleep 1; done
  if kill -0 "$going" 2>/dev/null; then bad "it had not finished"; kill "$going"; fi
  exec 7>&-
  sed 's/^/        /' "$work/log"
}
last() { grep -E '^(installed|by hand|error|newest)' "$work/log" | tail -1; }
says() { NEXMAP_TEST_FROM="$FROM" "$app/$inside" --version; }
is_updated() {
  if wait_for_window; then ok "it opened again"; else bad "it did not open again"; fi
  sleep 6
  is "the app is" "$(recorded) $(says)" "$TO NexMap $TO"
  is "downloads left" "$(names "$downloads")" ''
}
is_as_before() {
  is "the app is" "$(recorded) $(says)" "$FROM NexMap $FROM"
  is "left beside it" "$(find "$(dirname "$app")" -maxdepth 1 -iname '.nexmap*' | tr '\n' ' ')" ''
  is "disk images left open" "$(hdiutil info | grep -c 'updates/mount-')" 0
}

begin "Projects of $FROM"
close_all
rm -rf "$data" "$projects"; mkdir -p "$data" "$projects"
cp "$DIST"/written/*.nexmap "$projects/"; cp "$DIST/written/catalogue.sqlite" "$data/"
put "$FROM"; open "$app"; wait_for_window; sleep 4; shot 30-released; close_all
kept >"$OUT/kept-before.txt"

begin "Update"
start_over; go
if until_said '^ready'; then ok "downloaded and checked"; else bad "no download"; fi
press_install; finish
is "it ends with" "$(last)" installed
is_updated

begin "The network goes away halfway"
start_over; go NEXMAP_TEST_SLOW=1
until_said '^begins'; sleep 2
lsof -nP -a -p "$(pgrep -x nexmap)" -iTCP -sTCP:ESTABLISHED -Fn | sed -n 's/.*->\(.*\):443$/\1/p' | tr -d '[]' | sort -u |
  sed 's/.*/block drop quick from any to &\nblock drop quick from & to any/' >"$work/away"
sed 's/^/        # /' "$work/away"
sudo pfctl -q -e -f "$work/away" 2>/dev/null
finish 90
sudo pfctl -q -d 2>/dev/null; sudo pfctl -q -F all -f /etc/pf.conf 2>/dev/null
is "it ends with" "$(last)" 'error The connection was lost.*'
is "part of the download is kept" "$(find "$downloads" -name '*.part' -size +0 | wc -l | tr -d ' ')" 1
is_as_before
go; until_said '^ready'
is "it carries on" "$(sed -n 's/^begins at //p' "$work/log")" '[1-9]*'
press_install; finish; is_updated

# Changes the one byte at a place to another, whatever it was. A fixed one can be there already.
damage() {
  local was
  was=$(dd if="$1" bs=1 skip="$2" count=1 2>/dev/null | od -An -tu1 | tr -d ' ')
  printf "\\$(printf %03o $((was ^ 1)))" | dd of="$1" bs=1 seek="$2" conv=notrunc 2>/dev/null
}

begin "A damaged download"
start_over; go; until_said '^ready'
file=$(sed -n 's/^ready //p' "$work/log")
damage "$file" 500000
press_install; finish
is "it ends with" "$(last)" 'error The download was damaged*'
is_as_before

begin "No room for the download"
hdiutil create -quiet -size 12m -fs HFS+ -volname Small -ov "$work/small.dmg"
hdiutil attach -quiet -nobrowse "$work/small.dmg"
start_over
folder=/Volumes/Small/updates; go; folder=
finish
is "it ends with" "$(last)" 'error The disk is full.*'
is_as_before
hdiutil detach -quiet /Volumes/Small -force

begin "No room for the new version"
size=$(du -sm "$app" | cut -f1)
hdiutil create -quiet -size $((size + size / 2 + 20))m -fs HFS+ -volname Small -ov "$work/small.dmg"
hdiutil attach -quiet -nobrowse "$work/small.dmg"
start_over /Volumes/Small; go; until_said '^ready'
press_install; finish
is "it ends with" "$(last)" 'error The disk is full.*'
is_as_before
hdiutil detach -quiet /Volumes/Small -force

begin "The folder may not be written to"
mkdir -p "$work/shut"
start_over "$work/shut"; go; until_said '^ready'
chmod 555 "$work/shut"
press_install; finish; sleep 5
shot 31-by-hand
chmod 755 "$work/shut"
is "it ends with" "$(last)" 'by hand *'
is "the new version is open in Finder" "$(names /Volumes/NexMap)" '*NexMap.app*'
hdiutil detach -quiet /Volumes/NexMap -force
is "the app is" "$(recorded)" "$FROM"

begin "A newer version than that is there"
start_over; go; until_said '^ready'
printf '#!/bin/sh\necho "NexMap 9.9.9"\n' >"$work/future"; chmod +x "$work/future"
mv "$work/future" "$app/$inside"
press_install; finish; sleep 2
is "it ends with" "$(last)" installed
is "the program says" "$(says)" "NexMap 9.9.9"

begin "The new version does not open"
start_over; go; until_said '^ready'
# What was kept has to be the released app.
cp "$work/released" "$work/back" && mv "$work/back" "$app/$inside"
# It is watched for before it can begin, as its window is there within a second.
caught() { if wait "$1"; then ok "start $2 was ended before its window"; else bad "start $2 was not seen"; fi; }
drive catch "$downloads/nexmap-start-1" 60 & watching=$!
press_install; finish
caught $watching 1
drive catch "$downloads/nexmap-start-2" 60 & watching=$!
open "$app"
caught $watching 2
sleep 1; open "$app"
wait_for_window; sleep 6
shot 32-went-back
is "the app is" "$(recorded) $(says)" "$FROM NexMap $FROM"
is "left beside it" "$(find /Applications -maxdepth 1 -iname '.nexmap*' | tr '\n' ' ')" ''
codesign --verify --strict --deep "$app" && ok "it is whole"
if wait_for 10 eval 'tell | grep -q "$TO did not open"'; then ok "it says so"; else bad "it does not say so"; fi
close_all

begin "Projects"
kept >"$OUT/kept-after.txt"
if diff "$OUT/kept-before.txt" "$OUT/kept-after.txt" | cut -c1-400; [[ "${PIPESTATUS[0]}" == 0 ]]; then
  ok "projects and settings are as they were"
else
  bad "projects or settings were changed"
fi
finish_all
