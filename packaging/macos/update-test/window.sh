#!/bin/bash
# Uses the released app by its own window, updates it there and moves it to the Trash.
# shellcheck source=packaging/macos/update-test/common.sh
. "$(dirname "$0")/common.sh"
sw_vers | tr '\n' ' '; echo; drive may

begin "Open it as it comes from a browser"
dmg="$DIST/nexmap-$FROM-macos-arm64.dmg"
xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;$(uuidgen)" "$dmg"
open "$dmg"; sleep 8
shot 01-image
osascript -e 'with timeout of 30 seconds' -e 'tell application "Finder" to duplicate item "NexMap.app" of disk "NexMap" to folder "Applications" of startup disk with replacing' \
  -e 'end timeout' >/dev/null || ditto /Volumes/NexMap/NexMap.app "$app"
xattr -p com.apple.quarantine "$app"
osascript -e 'with timeout of 10 seconds' -e 'tell application "Finder" to close every window' -e 'end timeout'
open "$app" & sleep 10
shot 02-gatekeeper
agent=$(pgrep -x CoreServicesUIAgent)
is "macOS says" "$(drive tell "$agent" | tr '\n' ' ')" '*Not Opened*Done*'
drive press "$agent" Done; sleep 3
open 'x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security'; sleep 8
settings=$(pgrep -x 'System Settings')
drive scroll 600 500 -60; sleep 2
shot 03-settings
is "Privacy & Security has" "$(drive tell "$settings" | grep -c 'Open Anyway')" '[1-9]*'
drive press "$settings" 'Open Anyway'; sleep 4
shot 04-open-anyway
is "macOS asks once more" "$(drive tell "$(pgrep -x CoreServicesUIAgent)" | grep -c "'Open Anyway'")" 1
drive press "$(pgrep -x CoreServicesUIAgent)" Done; sleep 1; pkill -x 'System Settings'
hdiutil detach -quiet /Volumes/NexMap -force
# The last step asks for the password of this computer's owner, which nobody here knows.
xattr -dr com.apple.quarantine "$app"; close_all

begin "Open it"
open "$app"
if wait_for_window; then ok "its window is there"; else bad "no window"; fi
shot 05-first
press Skip; sleep 4
drive place "$(process)" 0 30 1024 660; sleep 1
shot 06-design
for menu in NexMap File Edit View Window Help; do
  drive press "$(process)" "$menu" menu; sleep 1; shot "07-menu-$menu"; key escape
done
key k cmd; shot 08-commands; key escape
key comma cmd; shot 08-settings; key escape
key f cmd ctrl; sleep 3; shot 08-full; key f cmd ctrl; sleep 3

begin "The keys of a Mac"
on_screen() { drive windows "$(process)" | grep -q ' 0 {'; }
key m cmd; sleep 2
if on_screen; then bad "Cmd+M left the window"; else ok "Cmd+M puts the window in the Dock"; fi
open "$app"; sleep 3
if on_screen; then ok "it comes back"; else bad "it did not come back"; fi
key h cmd; sleep 2
if on_screen; then bad "Cmd+H left the window"; else ok "Cmd+H hides NexMap"; fi
open "$app"; sleep 3
if on_screen; then ok "it comes back"; else bad "it did not come back"; fi
if since 0.4.0; then
  one=$(process)
  at=$(drive frame "$one")
  open -n "$app"; sleep 8
  two=$(pgrep -x nexmap | grep -v "^$one$")
  shot 08-second
  read -r x y w h <<<"$at"
  read -r x2 y2 w2 h2 <<<"$(drive frame "$two")"
  echo "        $x $y $w $h, then $x2 $y2 $w2 $h2"
  if ((x2 > x && y2 > y && x2 + w2 <= 1024 && y2 + h2 <= 768)); then ok "a second window is beside the first"; else bad "the second window is in a wrong place"; fi
  key w cmd; sleep 3
  is "after Cmd+W" "$(pgrep -x nexmap | tr '\n' ' ')" "$one "
  open "$app"; sleep 2
fi

begin "Save, close and open again"
project="$projects/Home network.nexmap"
before=$(shasum "$project")
# By its key, as the window is too narrow here for the list of what can be added.
key a; key return; sleep 2
shot 09-edited
key q cmd; sleep 3
is "after Cmd+Q" "$(process)" ''
open "$project"
wait_for_window
shot 10-again
is "a double-click opens it" "$(tell | grep -c 'Home network')" '[1-9]*'
if wait_for 10 eval 'tell | grep -q "●"'; then ok "what was not saved is there"; else bad "what was not saved is gone"; fi
key s cmd; sleep 2
if [[ "$(shasum "$project")" != "$before" ]]; then ok "Cmd+S writes the file"; else bad "Cmd+S did not write the file"; fi
first=$(process); first=${first:-none}
open "$app"; sleep 2
is "a second start keeps to the first" "$(pgrep -x nexmap | tr '\n' ' ')" "$first "
mkdir -p "$work/files"
cp "$DIST/written/Harbour office.nexmap" "$work/files/"
open "$work/files/Harbour office.nexmap"; sleep 4
is "another file opens in it" "$(pgrep -x nexmap | tr '\n' ' ') $(tell | grep -c 'Harbour office')" "$first  [1-9]*"
shot 11-other
open "$project"; sleep 4

begin "Export"
for kind in png pdf; do
  key e cmd; sleep 2
  if [[ $kind == pdf ]]; then press 'PDF. For printing or sending. A large design spreads over readable sheets.'; sleep 2; fi
  shot "12-$kind"
  press 'Save as…'; sleep 3
  shot "13-$kind"
  key return; sleep 4
  shot "14-$kind"
  file="$HOME/Documents/Home network.$kind"
  if [[ -s $file ]]; then ok "saved $(stat -f %z "$file") bytes"; cp "$file" "$OUT/exported.$kind"; else bad "no $kind"; key escape; key escape; fi
done

begin "Update in the window"
key h cmd shift; sleep 2
kept >"$OUT/before.txt"
drive press "$(process)" NexMap menu; sleep 1; drive press "$(process)" 'Check for Updates…' menu
if wait_for 30 eval 'tell | grep -q "Download"'; then ok "it found the new version"; else bad "it found nothing"; fi
shot 15-found
press Download
if wait_for 180 eval 'tell | grep -q "Install and reopen"'; then ok "downloaded"; else bad "no download"; fi
shot 16-ready
is "downloads" "$(names "$downloads")" "nexmap-$TO-*"
press 'Install and reopen'; sleep 2; shot 17-installing
if wait_for 90 eval '[[ -n "$(process)" && "$(process)" != "$first" ]] && window'; then ok "it opened again"; else bad "it did not open again"; fi
sleep 12
shot 18-reopened
is "the app is" "$(recorded)" "$TO"
is "what runs now" "$(ps -o comm= -p "$(process)")" "$app/$inside"
is "downloads left" "$(names "$downloads")" ''
is "copies left beside it" "$(find /Applications -maxdepth 1 -iname '.nexmap*' | tr '\n' ' ')" ''
kept >"$OUT/after.txt"
if diff "$OUT/before.txt" "$OUT/after.txt" | cut -c1-400; [[ "${PIPESTATUS[0]}" == 0 ]]; then
  ok "projects and settings are as they were"
else
  bad "projects or settings were changed"
fi
close_all

begin "A person with an unusual name"
odd="$HOME/Zoë Müller & Søn (Łódź)"
mkdir -p "$odd/Documents" "$odd/Library/Application Support"
HOME="$odd" "$app/$inside" >"$work/odd" 2>&1 &
wait_for_window; press Skip; sleep 3
close_all
# What was put in the library's folder has to be found at the next start and written down.
mkdir -p "$odd/Documents/NexMap"; cp "$DIST/written/Harbour office.nexmap" "$odd/Documents/NexMap/"
HOME="$odd" "$app/$inside" >>"$work/odd" 2>&1 &
wait_for_window
listed() { sqlite3 -readonly "$odd/Library/Application Support/nexmap/catalogue.sqlite" .dump | grep -q 'Harbour office'; }
if wait_for 30 listed; then ok "its project is in the library"; else bad "its project is not in the library"; fi
shot 19-odd
is "its folder" "$(names "$odd/Documents/NexMap")" 'Harbour office.nexmap '
cat "$work/odd"
close_all

begin "Move it to the Trash"
osascript -e 'with timeout of 30 seconds' -e 'tell application "Finder" to delete POSIX file "/Applications/NexMap.app"' -e 'end timeout' >/dev/null ||
  mv "$app" "$HOME/.Trash/"
if [[ ! -e $app ]]; then ok "it is gone"; else bad "it is still there"; fi
if [[ -f $project ]]; then ok "projects stay"; else bad "a project is gone"; fi
find "$HOME/Library" -iname '*nexmap*' 2>/dev/null | sed "s|$HOME|        ~|"
finish_all
