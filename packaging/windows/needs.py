#!/usr/bin/env python3
"""Checks that a program needs only what every Windows has: needs.py <nexmap.exe>

The computers that build NexMap have Microsoft's runtime for C++ installed, and so do many
others, so a program that needs it works there and fails on a new computer.
"""
import re
import struct
import sys

NOT_IN_WINDOWS = re.compile(r"(vcruntime|msvcp|msvcr|concrt|vcomp|vccorlib|mfc)\d+.*\.dll|ucrtbased\.dll", re.I)


def needs(data):
    """The libraries in the program's own list, and in the list of those it loads later."""
    header = struct.unpack_from("<I", data, 0x3C)[0]
    if data[header : header + 4] != b"PE\0\0":
        raise ValueError("this is not a Windows program")
    count = struct.unpack_from("<H", data, header + 6)[0]
    options = header + 24
    after = options + struct.unpack_from("<H", data, header + 20)[0]
    if struct.unpack_from("<H", data, options)[0] != 0x20B:
        raise ValueError("this is not a 64-bit program")
    sections = [struct.unpack_from("<8sIIII", data, after + 40 * n) for n in range(count)]

    def place(address):
        for _, size, start, stored, at in sections:
            if start <= address < start + max(size, stored):
                return address - start + at
        raise ValueError("its list of libraries points nowhere")

    # Which list it is, how long an entry is, and which of its fields is the name.
    for list_, fields, name in ((1, 5, 3), (13, 8, 1)):
        address = struct.unpack_from("<I", data, options + 112 + 8 * list_)[0]
        if not address:
            continue
        at = place(address)
        while (entry := struct.unpack_from("<%dI" % fields, data, at))[name]:
            start = place(entry[name])
            yield data[start : data.index(b"\0", start)].decode("ascii")
            at += 4 * fields


def main():
    with open(sys.argv[1], "rb") as program:
        found = sorted(set(needs(program.read())), key=str.lower)
    print("It needs", ", ".join(found))
    missing = [name for name in found if NOT_IN_WINDOWS.fullmatch(name)]
    if missing or not found:
        sys.exit("Not every Windows has " + (", ".join(missing) or "what it needs"))


if __name__ == "__main__":
    main()
