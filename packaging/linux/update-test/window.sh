#!/bin/bash
# Updates the released app itself, by its own window on a screen in memory: window.sh <kind>
# shellcheck source=packaging/linux/update-test/common.sh
. "$(dirname "$0")/common.sh"
work=/tmp/window
rm -rf "$work" "$person_home/.local" "$person_home/Documents" "$person_home/Downloads"
mkdir -p "$work"
# Projects and settings that version has written, as docs/FORMAT.md tells.
projects="$person_home/Documents/NexMap"
mkdir -p "$projects" "$data"
cp /dist/written/*.nexmap "$projects/"
cp /dist/written/catalogue.sqlite "$data/"
chown -R person:person "$person_home"
export DISPLAY=:9
Xvfb :9 -screen 0 1400x900x24 >"$work/screen" 2>&1 &
sleep 3
openbox >/dev/null 2>&1 &
sleep 1

shot() { import -window root "/out/$(printf '%s' "$1")-$kind.png" 2>/dev/null; }
app() { pgrep -x nexmap | head -1; }
window() { xdotool search --onlyvisible --class nexmap 2>/dev/null | tail -1; }
wait_for_window() {
  for _ in $(seq 60); do [[ -n "$(window)" ]] && break; sleep 1; done
  sleep 4
}

begin "Open $FROM"
if [[ -n "$(recorded)" ]]; then remove; fi
install_first "$old"
is "the package manager says" "$(recorded)" "$FROM"
as_person DISPLAY=:9 XDG_RUNTIME_DIR=/tmp /usr/bin/nexmap >"$work/log" 2>&1 &
wait_for_window
first=$(app)
if [[ -n "$(window)" ]]; then ok "its window is there"; else bad "no window"; sed 's/^/        /' "$work/log"; fi
xdotool windowsize "$(window)" 1280 840 windowmove "$(window)" 0 0
xdotool windowfocus "$(window)"
sleep 2
shot 1-open
width=1280 height=840
click() {
  xdotool mousemove --window "$(window)" "$1" "$2"
  sleep 1
  xdotool click 1
}
# Past the welcome, by "Skip" in the corner.
click $((width - 40)) $((height - 33))
sleep 5
shot 1-library
# What the app has written down, but for what it notes about updates, its window and what it
# found in a project. The same as in packaging/update-test/kept.py.
kept() {
  python3 - "$data/catalogue.sqlite" <<'PY'
import json, sqlite3, sys
def lasting(row):
    if not str(row[0]).startswith("design:"):
        return row
    found = json.loads(row[1])
    for part in ("looked", "faults", "warranty"):
        found.pop(part, None)
    return (row[0], json.dumps(found, sort_keys=True), *row[2:])
db = sqlite3.connect("file:%s?mode=ro" % sys.argv[1], uri=True)
for (table,) in db.execute("select name from sqlite_master where type = 'table' order by 1").fetchall():
    rows = [r for r in db.execute('select * from "%s"' % table) if r[0] not in ("updates", "place", "window", "issues-counted-by")]
    if table == "settings":
        rows = list(map(lasting, rows))
    print(table, len(rows), sorted(map(repr, rows)))
PY
  (cd "$projects" && find . -type f -exec sha256sum {} + | sort)
}
kept >"$work/before"
is "projects it knows" "$(sed -n 's/^projects\{0,1\} \([0-9]*\) .*/\1/p' "$work/before")" "[1-9]*"

begin "Check for updates"
xdotool key ctrl+k
sleep 2
xdotool type --delay 60 "check for updates"
sleep 2
xdotool key Return
sleep 8
shot 2-found
# The last button of the window about new versions, which is 620 by 600 in the middle.
press() { click $((width / 2 + 310 - 24 - 40)) $((height / 2 + 300 - 32)); }
press
for _ in $(seq 120); do
  [[ -n "$(find "$data/updates" -name "nexmap-*.$kind" 2>/dev/null)" ]] && break
  sleep 1
done
sleep 2
shot 3-ready
is "downloaded" "$(find "$data/updates" -name "nexmap-*.$kind" -printf '%f')" "nexmap-$TO-*"

begin "Install and reopen"
as_person /usr/bin/python3 /test/agent.py answer "$first" person "$PASSWORD" >"$work/agent" 2>&1 &
sleep 2
press
sleep 3
shot 4-installing
for _ in $(seq 180); do
  [[ -n "$(app)" && "$(app)" != "$first" && -n "$(window)" ]] && ! kill -0 "$first" 2>/dev/null && break
  sleep 1
done
sleep 12
shot 5-reopened
sed 's/^/        /' "$work/agent"
is "the package manager says" "$(recorded)" "$TO"
is "what runs now" "$(readlink "/proc/$(app)/exe") $(tr '\0' ' ' <"/proc/$(app)/cmdline")" \
  "/usr/bin/nexmap /usr/bin/nexmap --after-update "
if [[ -n "$(app)" && "$(app)" != "$first" ]]; then ok "it is a new process"; else bad "it did not open again"; fi
if [[ -n "$(window)" ]]; then ok "its window is there"; else bad "no window"; fi
is "downloads left" "$(find "$data/updates" -type f 2>/dev/null | wc -l)" 0
kept >"$work/after"
if diff "$work/before" "$work/after" | cut -c1-600; [[ "${PIPESTATUS[0]}" == 0 ]]; then
  ok "projects and settings are as they were"
else
  bad "projects or settings were changed"
fi
pkill -x nexmap
sleep 2

echo
echo "$failures wrong"
exit "$((failures > 0))"
