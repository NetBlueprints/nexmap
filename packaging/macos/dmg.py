#!/usr/bin/env python3
"""Lays out the window of the disk image: dmg.py <mounted image>

Finder keeps how a folder looks in a file called .DS_Store. Asking Finder to write it needs
a person at the screen, so it is written here: a window with the app on the left, the
Applications folder on the right, and a picture behind them. The picture has to be in the
image already, as .background/background.tiff.
"""
import os
import plistlib
import struct
import sys

WINDOW = (640, 400)
TITLE_BAR = 28
ICON = 128
# The middle of each icon.
PLACES = {"NexMap.app": (170, 185), "Applications": (470, 185)}
SINCE_1904 = 2082844800


def alias(volume, *inside):
    """How Finder names the picture: by its path, and by its numbers on this volume."""
    path = os.path.join(volume, *inside)
    name, title = inside[-1], os.path.basename(volume)
    about, folder, whole = os.stat(path), os.stat(os.path.dirname(path)), os.stat(volume)
    made, born = (int(of.st_birthtime) + SINCE_1904 for of in (about, whole))
    data = struct.pack(
        ">h28pI2shI64pII4s4shhI2s10s",
        0, title.encode(), born, b"H+", 0, folder.st_ino, name.encode(), about.st_ino, made,
        b"\0" * 4, b"\0" * 4, -1, -1, 0, b"\0\0", b"\0" * 10,
    )

    def wide(text):
        return struct.pack(">h", len(text)) + text.encode("utf-16-be")

    for tag, value in [
        (0, inside[-2].encode()),
        (1, struct.pack(">I", folder.st_ino)),
        (2, ":".join((title, *inside)).encode()),
        (14, wide(name)),
        (15, wide(title)),
        (18, "/".join(("", *inside)).encode()),
        (19, volume.encode()),
    ]:
        data += struct.pack(">hh", tag, len(value)) + value + b"\0" * (len(value) % 2)
    data += struct.pack(">hh", -1, 0)
    return struct.pack(">4shh", b"\0" * 4, 8 + len(data), 2) + data


def records(picture):
    """What is known of each file, in the order the file wants: by name, then by kind."""
    window = {
        "WindowBounds": "{{200, 160}, {%d, %d}}" % (WINDOW[0], WINDOW[1] + TITLE_BAR),
        "ContainerShowSidebar": False,
        "ShowSidebar": False,
        "ShowStatusBar": False,
        "ShowPathbar": False,
        "ShowTabView": False,
        "ShowToolbar": False,
    }
    icons = {
        "viewOptionsVersion": 1,
        "backgroundType": 2,
        "backgroundColorRed": 1.0,
        "backgroundColorGreen": 1.0,
        "backgroundColorBlue": 1.0,
        "backgroundImageAlias": picture,
        "arrangeBy": "none",
        "gridOffsetX": 0.0,
        "gridOffsetY": 0.0,
        "gridSpacing": 100.0,
        "iconSize": float(ICON),
        "textSize": 13.0,
        "labelOnBottom": True,
        "showIconPreview": False,
        "showItemInfo": False,
        "scrollPositionX": 0.0,
        "scrollPositionY": 0.0,
    }

    def blob(data):
        return b"blob" + struct.pack(">I", len(data)) + data

    def listed(of):
        return blob(plistlib.dumps(of, fmt=plistlib.FMT_BINARY))

    found = [
        (".", b"bwsp", listed(window)),
        (".", b"icvp", listed(icons)),
        (".", b"vSrn", b"long" + struct.pack(">I", 1)),
    ]
    for name, (x, y) in PLACES.items():
        found.append((name, b"Iloc", blob(struct.pack(">IIII", x, y, 0xFFFFFFFF, 0xFFFF0000))))
    return sorted(found, key=lambda one: (one[0].lower(), one[1]))


def store(found):
    """The file itself: blocks in sizes that are powers of two, of which one holds it all."""
    leaf = struct.pack(">II", 0, len(found))
    for name, kind, value in found:
        leaf += struct.pack(">I", len(name)) + name.encode("utf-16-be") + kind + value

    free = {size: [] for size in range(5, 32)}
    free[31] = [0]

    def take(length):
        wanted = max(5, (length - 1).bit_length())
        size = min(n for n in free if n >= wanted and free[n])
        at = free[size].pop(0)
        while size > wanted:
            size -= 1
            free[size].append(at + (1 << size))
        return at, wanted

    header, _ = take(32)
    assert header == 0
    root, top, page = take(2048), take(20), take(max(4096, len(leaf)))
    index = struct.pack(">II", 3, 0)
    index += b"".join(struct.pack(">I", at | size) for at, size in (root, top, page))
    index += b"\0" * 4 * (256 - 3)
    index += struct.pack(">I", 1) + b"\x04DSDB" + struct.pack(">I", 1)
    for size in range(32):
        spare = sorted(free.get(size, []))
        index += struct.pack(">I", len(spare)) + b"".join(struct.pack(">I", at) for at in spare)
    # The page, how many levels are above it, how many records and pages, and a page's size.
    tree = struct.pack(">IIIII", 2, 0, len(found), 1, 4096)

    whole = bytearray(max(at + (1 << size) for at, size in (root, top, page)))
    size = 1 << root[1]
    whole[0:32] = struct.pack(">4sIII", b"Bud1", root[0], size, root[0]) + bytes.fromhex("0000100c00000087") + b"\0" * 8
    for (at, _), data in ((root, index), (top, tree), (page, leaf)):
        whole[at : at + len(data)] = data
    # Every place in it is counted from here.
    return struct.pack(">I", 1) + bytes(whole)


def main():
    volume = os.path.realpath(sys.argv[1])
    picture = alias(volume, ".background", "background.tiff")
    with open(os.path.join(volume, ".DS_Store"), "wb") as out:
        out.write(store(records(picture)))


if __name__ == "__main__":
    main()
