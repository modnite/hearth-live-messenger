#!/usr/bin/env python3
"""Lets a program built on a new distribution start on older ones (Ubuntu 22.04, Mint 21, Debian 12).

Rust's standard library asks for a few new glibc functions only if they are there (weak symbols), but the linker still notes
their glibc version as required, and an older system then refuses to start the program. This marks those versions as optional.
Fails when the program really needs a version newer than the one given.
Usage: older_glibc.py FILE OLDEST   (for example 2.35)"""
import struct
import sys

path, oldest = sys.argv[1], tuple(map(int, sys.argv[2].split(".")))
data = bytearray(open(path, "rb").read())
assert data[:6] == b"\x7fELF\x02\x01", "not a 64-bit little-endian ELF file"
at, size, count = struct.unpack_from("<Q", data, 0x28)[0], *struct.unpack_from("<HH", data, 0x3A)
sections = {}  # by type: file offset, size
for i in range(count):
    _, kind, _, _, offset, length = struct.unpack_from("<IIQQQQ", data, at + i * size)
    link = struct.unpack_from("<I", data, at + i * size + 40)[0]
    sections[kind] = (offset, length, struct.unpack_from("<Q", data, at + link * size + 24)[0])

DYNSYM, VERSYM, VERNEED = 11, 0x6FFFFFFF, 0x6FFFFFFE
symbols, length, names = sections[DYNSYM]


def text(offset):
    return data[names + offset:data.index(0, names + offset)].decode()


strong = {}  # version index -> names of the symbols that must be there
for i in range(length // 24):
    name, info, _, section = struct.unpack_from("<IBBH", data, symbols + i * 24)
    if section == 0 and info >> 4 != 2:
        index = struct.unpack_from("<H", data, sections[VERSYM][0] + i * 2)[0] & 0x7FFF
        strong.setdefault(index, []).append(text(name))

need, bad = sections[VERNEED][0], []
while True:
    _, versions, _, aux, following = struct.unpack_from("<HHIII", data, need)
    entry = need + aux
    for _ in range(versions):
        _, flags, index, name, step = struct.unpack_from("<IHHII", data, entry)
        version = text(name)
        number = version.removeprefix("GLIBC_")
        if number != version and number[0].isdigit() and tuple(map(int, number.split("."))) > oldest:
            if index in strong:
                bad.append(f"{version}: {', '.join(strong[index])}")
            else:
                struct.pack_into("<H", data, entry + 4, flags | 2)  # VER_FLG_WEAK
                print(f"{version} is optional now")
        entry += step
    if not following:
        break
    need += following
if bad:
    sys.exit("needs a newer glibc: " + "; ".join(bad))
open(path, "wb").write(data)
