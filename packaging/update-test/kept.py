#!/usr/bin/env python3
"""Prints what the app has written down, but for what it notes about updates, its window and
what it found in a project, and the checksum of every project:
kept.py <catalogue.sqlite> <folder of projects>
"""
import hashlib
import json
import pathlib
import sqlite3
import sys

catalogue, projects = map(pathlib.Path, sys.argv[1:])
sys.stdout.reconfigure(encoding="utf-8")
db = sqlite3.connect(catalogue.absolute().as_uri() + "?mode=ro", uri=True)
passing = ("updates", "place", "window", "issues-counted-by")


def lasting(row):
    """Without what a version works out from the file of a project, for its list."""
    if not str(row[0]).startswith("design:"):
        return row
    found = json.loads(row[1])
    for part in ("looked", "faults", "warranty"):
        found.pop(part, None)
    return (row[0], json.dumps(found, sort_keys=True), *row[2:])


for (table,) in db.execute("select name from sqlite_master where type = 'table' order by 1").fetchall():
    rows = [row for row in db.execute('select * from "%s"' % table) if row[0] not in passing]
    if table == "settings":
        rows = list(map(lasting, rows))
    if table == "drafts":
        # Unsaved work is written once more when its window closes.
        rows = [row[:1] + row[2:] for row in rows]
    print(table, len(rows), sorted(map(repr, rows)))
for path in sorted(projects.rglob("*")):
    if path.is_file():
        print(hashlib.sha256(path.read_bytes()).hexdigest(), path.relative_to(projects))
