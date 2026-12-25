#!/bin/bash
here="$(cd "$(dirname "$0")" && pwd)"
swiftc -O -o /tmp/drive "$here/drive.swift" || exit 1
drive() { /tmp/drive "$@"; }
shot() { screencapture -x "$OUT/$1.png"; }
sw_vers; csrutil status; spctl --status; system_profiler SPDisplaysDataType; drive may
dmg="$DIST/nexmap-$FROM-macos-arm64.dmg"
shot 0-desktop
xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;$(uuidgen)" "$dmg"
hdiutil attach "$dmg" -nobrowse
ls -la /Volumes/NexMap
ditto /Volumes/NexMap/NexMap.app /Applications/NexMap.app
xattr -lr /Applications/NexMap.app | head
spctl --assess -vv /Applications/NexMap.app
(open /Applications/NexMap.app; echo "open said $?") &
sleep 12
shot 1-gatekeeper
drive windows
pgrep -fl nexmap
pkill -x CoreServicesUIAgent
hdiutil detach /Volumes/NexMap
xattr -dr com.apple.quarantine /Applications/NexMap.app
open /Applications/NexMap.app
sleep 12
shot 2-open
app=$(pgrep -x nexmap)
drive windows "$app"
drive tell "$app" | head -200
drive press "$app" Skip; sleep 5
shot 3-skipped
drive tell "$app" | grep -v AXMenu | head -100
drive key k cmd; sleep 2
shot 4-palette
