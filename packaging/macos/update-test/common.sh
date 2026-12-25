# What cases.sh and window.sh share. $DIST holds what the workflow gathers, and $OUT gets
# the pictures.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
app=/Applications/NexMap.app
inside=Contents/MacOS/nexmap
data="$HOME/Library/Application Support/nexmap"
projects="$HOME/Documents/NexMap"
downloads="$data/updates"
work=/tmp/nexmap-work
mkdir -p "$work"
failures=0
[[ -x $work/drive ]] || swiftc -O -o "$work/drive" "$here/drive.swift" 2>/dev/null || exit 1

ok() { echo "  ok    $*"; }
bad() { echo "  WRONG $*"; failures=$((failures + 1)); }
# is <what> <found> <expected pattern>
is() {
  # shellcheck disable=SC2053
  if [[ "$2" == $3 ]]; then ok "$1: $2"; else bad "$1: found '$2', expected '$3'"; fi
}
begin() { echo; echo "== $*"; }
# wait_for <seconds> <command ...>
wait_for() {
  local end=$((SECONDS + $1))
  shift
  while ((SECONDS < end)); do "$@" >/dev/null 2>&1 && return; sleep 0.3; done
  "$@" >/dev/null 2>&1
}
drive() { "$work/drive" "$@"; }
shot() { screencapture -x "$OUT/$1.png"; }
process() { pgrep -x nexmap | tail -1; }
window() { [[ -n "$(process)" ]] && drive windows "$(process)" | grep -q ' 0 {'; }
wait_for_window() { wait_for "${1:-60}" window; sleep 4; }
tell() { drive tell "$(process)"; }
press() { drive press "$(process)" "$1" || bad "could not press '$1'"; sleep 1; }
key() { drive key "$@"; sleep 1; }
close_all() { pkill -9 -x nexmap; sleep 1; }
recorded() { defaults read "${1:-$app}/Contents/Info.plist" CFBundleShortVersionString 2>/dev/null; }
kept() { python3 "$here/../../update-test/kept.py" "$data/catalogue.sqlite" "$projects"; }
names() { find "$1" -mindepth 1 -maxdepth 1 -exec basename {} \; 2>/dev/null | sort | tr '\n' ' '; }

# since <version>: whether the first version has what came with this one. $OWN is set when it
# is made from this source, whatever number it has.
since() { [[ -n "${OWN:-}" || "$(printf '%s\n%s\n' "$FROM" "$1" | sort -V | head -1)" == "$1" ]]; }

# put <version> [folder]: the released app, as if it had been dragged there.
put() {
  local image="$work/image" to="${2:-/Applications}"
  mkdir -p "$image"
  hdiutil attach -quiet -nobrowse -readonly -noverify -mountpoint "$image" "$DIST/nexmap-$1-macos-arm64.dmg"
  rm -rf "$to/NexMap.app" "$to/.NexMap.app.before-update" "$to/.NexMap-new.app"
  ditto "$image/NexMap.app" "$to/NexMap.app"
  hdiutil detach -quiet "$image" -force
  xattr -dr com.apple.quarantine "$to/NexMap.app" 2>/dev/null
}
finish_all() {
  echo
  echo "$failures wrong"
  exit "$((failures > 0))"
}
