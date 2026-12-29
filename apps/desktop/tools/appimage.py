#!/usr/bin/env python3
"""Makes an AppImage of type 2 from one static program.

An AppImage is a program followed by a squashfs image of its files. Most carry
a runtime that mounts the image and starts what is in it. Zeph needs no
files beside itself, so it is its own runtime and starts at once; the image is
for the tools that look inside an AppImage for its name and icon, or unpack it.

usage: appimage.py PROGRAM ENTRY ICON OUTPUT
"""
import os
import struct
import sys
import time
import zlib

BLOCK = 131072
NONE64 = 0xFFFFFFFFFFFFFFFF


class Meta:
    """A table kept in compressed blocks of 8 KB."""

    def __init__(self):
        self.done, self.open = b"", b""

    def at(self):
        return len(self.done), len(self.open)

    def add(self, data):
        self.open += data
        while len(self.open) >= 8192:
            self.flush(8192)

    def flush(self, n):
        part, self.open = self.open[:n], self.open[n:]
        small = zlib.compress(part, 9)
        self.done += struct.pack("<H", len(small)) + small if len(small) < len(part) else struct.pack("<H", len(part) | 0x8000) + part

    def end(self):
        if self.open:
            self.flush(len(self.open))
        return self.done


def squashfs(tree, now):
    """`tree`: a dict of names to a dict (a folder), bytes and mode, or a str (a link)."""
    data, inodes, dirs = bytearray(), Meta(), Meta()
    count = 0

    def number():
        nonlocal count
        count += 1
        return count

    def write(node, parent):
        """Write what a node holds, then itself; gives (place, kind, number)."""
        if isinstance(node, dict):
            me = number()
            below = sorted((name.encode(), write(n, me)) for name, n in node.items())
            start, offset = dirs.at()
            listing, i = b"", 0
            while i < len(below):
                block, first = below[i][1][0][0], below[i][1][2]
                run = []
                for name, ((b, o), kind, n) in below[i:i + 256]:
                    if b != block or not -32768 <= n - first <= 32767:
                        break
                    run.append(struct.pack("<HhHH", o, n - first, kind, len(name) - 1) + name)
                listing += struct.pack("<III", len(run) - 1, block, first) + b"".join(run)
                i += len(run)
            dirs.add(listing)
            folders = sum(isinstance(n, dict) for n in node.values())
            place = inodes.at()
            inodes.add(struct.pack("<HHHHII", 1, 0o755, 0, 0, now, me) + struct.pack("<IIHHI", start, 2 + folders, len(listing) + 3, offset, parent))
            return place, 1, me
        me = number()
        if isinstance(node, str):
            place = inodes.at()
            inodes.add(struct.pack("<HHHHII", 3, 0o777, 0, 0, now, me) + struct.pack("<II", 1, len(node)) + node.encode())
            return place, 3, me
        body, mode = node
        start, sizes = 96 + len(data), []
        for k in range(0, len(body), BLOCK):
            part = body[k:k + BLOCK]
            small = zlib.compress(part, 9)
            sizes.append(len(small) if len(small) < len(part) else len(part) | 1 << 24)
            data.extend(small if len(small) < len(part) else part)
        place = inodes.at()
        inodes.add(struct.pack("<HHHHII", 2, mode, 0, 0, now, me) + struct.pack("<IIII", start, 0xFFFFFFFF, 0, len(body)) + b"".join(struct.pack("<I", s) for s in sizes))
        return place, 2, me

    # The parent of the top is one more than there are.
    total = (lambda f: f(f, tree))(lambda f, n: 1 + (sum(f(f, c) for c in n.values()) if isinstance(n, dict) else 0))
    (block, offset), _, _ = write(tree, total + 1)
    out = bytes(data)
    inode_at = 96 + len(out)
    out += inodes.end()
    dir_at = 96 + len(out)
    out += dirs.end()
    owner = 96 + len(out)
    out += struct.pack("<H", 4 | 0x8000) + struct.pack("<I", 0)
    id_at = 96 + len(out)
    out += struct.pack("<Q", owner)
    # No fragments (their empty table still has a place), no extended attributes, no table for NFS.
    flags = 0x0010 | 0x0200
    head = struct.pack("<IIIIIHHHHHHQQQQQQQQ", 0x73717368, count, now, BLOCK, 0, 1, 17, flags, 1, 4, 0, block << 16 | offset, 96 + len(out), id_at, NONE64, inode_at, dir_at, owner, NONE64)
    out = head + out
    return out + bytes(-len(out) % 4096)


def end_of_program(b):
    """Where an ELF file ends by its own account; the image has to begin there."""
    assert b[:6] == b"\x7fELF\x02\x01", "not a 64-bit program"
    table, size, n = struct.unpack_from("<Q", b, 0x28)[0], *struct.unpack_from("<HH", b, 0x3A)
    end = table + size * n
    for i in range(n):
        kind, _, _, at, length = struct.unpack_from("<IQQQQ", b, table + i * size + 4)
        end = max(end, at + length) if kind != 8 else end
    return end


def main():
    program, entry, icon, output = sys.argv[1:]
    body, icon = open(program, "rb").read(), open(icon, "rb").read()
    entry = open(entry, "rb").read()
    end = end_of_program(body)
    assert end == len(body), f"the program has {len(body) - end} bytes after its end"
    marked = body[:8] + b"AI\x02" + body[11:]
    now = int(os.environ.get("SOURCE_DATE_EPOCH", time.time()))
    tree = {
        "AppRun": "usr/bin/zeph",
        ".DirIcon": "zeph.svg",
        "zeph.svg": (icon, 0o644),
        "zeph.desktop": (entry, 0o644),
        "usr": {
            "bin": {"zeph": (body, 0o755)},
            "share": {
                "applications": {"zeph.desktop": "../../../zeph.desktop"},
                "icons": {"hicolor": {"scalable": {"apps": {"zeph.svg": "../../../../../../zeph.svg"}}}},
            },
        },
    }
    with open(output + ".new", "wb") as f:
        f.write(marked + squashfs(tree, now))
    os.chmod(output + ".new", 0o755)
    os.replace(output + ".new", output)


main()
