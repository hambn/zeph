#!/usr/bin/env python3
"""Makes a .deb, an .rpm, a .tar.gz or a .zip from a folder, by the ending of its name.

The first two are for the package managers of Debian and Fedora and their
relatives, and hold the files where the system has them: the folder stands for
the top of the disk. The other two hold the folder itself. All are the same
for the same files, when SOURCE_DATE_EPOCH says of when they are.

usage: packages.py FOLDER VERSION x86_64|arm64 OUTPUT...
"""
import gzip
import hashlib
import io
import os
import struct
import sys
import tarfile
import time
import zipfile

SUMMARY = "Launcher, search and quick tools"
ABOUT = "Finds applications, files, windows and settings, and holds quick tools:\nclipboard history, maths, translation, colours, conversion and more."
HOME = "https://github.com/hambn/zeph"
NOW = int(os.environ.get("SOURCE_DATE_EPOCH", time.time()))


def files(folder):
    """Every file below the folder: (path from there, content, mode)."""
    found = []
    for at, _, names in os.walk(folder):
        for name in names:
            path = os.path.join(at, name)
            with open(path, "rb") as f:
                found.append((os.path.relpath(path, folder).replace(os.sep, "/"), f.read(), 0o755 if os.access(path, os.X_OK) else 0o644))
    return sorted(found)


def tar(entries, top="", folders=False):
    """A packed tar file. With `folders`, those on the way have entries too."""
    raw, seen = io.BytesIO(), set()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as t:
        def add(name, mode, data=None):
            i = tarfile.TarInfo(top + name)
            i.mode, i.mtime, i.uname, i.gname = mode, NOW, "root", "root"
            i.type, i.size = (tarfile.DIRTYPE, 0) if data is None else (tarfile.REGTYPE, len(data))
            t.addfile(i, None if data is None else io.BytesIO(data))
        for path, data, mode in entries:
            parts = path.split("/")
            for n in range(1, len(parts)) if folders else ():
                way = "/".join(parts[:n])
                if way not in seen:
                    seen.add(way)
                    add(way, 0o755)
            add(path, mode, data)
    return gzip.compress(raw.getvalue(), 9, mtime=NOW)


# Debian: an `ar` archive of what the package is and what it holds.

def deb(found, version, arch):
    control = "\n".join([
        "Package: zeph", f"Version: {version}", f"Architecture: {'amd64' if arch == 'x86_64' else 'arm64'}", f"Maintainer: Zeph ({HOME})",
        f"Installed-Size: {sum(len(d) for _, d, _ in found) // 1024 + 1}", "Recommends: curl", "Suggests: pulseaudio-utils", "Section: utils", "Priority: optional", f"Homepage: {HOME}",
        f"Description: {SUMMARY}", *(" " + line for line in ABOUT.split("\n")), ""])
    sums = "".join(f"{hashlib.md5(d).hexdigest()}  {p}\n" for p, d, _ in found)
    out = b"!<arch>\n"
    for name, data in [("debian-binary", b"2.0\n"), ("control.tar.gz", tar([("control", control.encode(), 0o644), ("md5sums", sums.encode(), 0o644)], "./")), ("data.tar.gz", tar(found, "./", True))]:
        out += f"{name:<16}{NOW:<12}{0:<6}{0:<6}{100644:<8}{len(data):<10}`\n".encode() + data + b"\n" * (len(data) % 2)
    return out


# Fedora and openSUSE: a header with all there is to know, signed by nobody, then the files.

INT16, INT32, TEXT, BYTES, TEXTS, WORDS = 3, 4, 6, 7, 8, 9


def header(region, tags):
    """Numbered values, each of a kind, under a first entry that spans them all."""
    index, store = b"", b""
    for tag, (kind, v) in sorted(tags.items()):
        many = v if isinstance(v, list) else [v]
        if kind in (INT16, INT32):
            size = 2 if kind == INT16 else 4
            store += bytes(-len(store) % size)
            data = b"".join(n.to_bytes(size, "big") for n in many)
        else:
            data = v if kind == BYTES else b"".join(s.encode() + b"\0" for s in many)
        index += struct.pack(">IIII", tag, kind, len(store), len(data) if kind == BYTES else len(many))
        store += data
    count = len(tags) + 1
    first = struct.pack(">IIII", region, BYTES, len(store), 16)
    store += struct.pack(">IIiI", region, BYTES, -16 * count, 16)
    return b"\x8e\xad\xe8\x01" + bytes(4) + struct.pack(">II", count, len(store)) + first + index + store


def cpio(found):
    out = b""
    for n, (path, data, mode) in enumerate([*found, ("TRAILER!!!", b"", None)], 1):
        end = mode is None
        name = (path if end else "./" + path).encode() + b"\0"
        kind = 0 if end else 0o100000 | mode
        fields = [0 if end else n, kind, 0, 0, 1, 0 if end else NOW, len(data), 0, 0, 0, 0, len(name), 0]
        out += b"070701" + "".join(f"{f:08x}" for f in fields).encode() + name
        out += bytes(-len(out) % 4) + data
        out += bytes(-len(out) % 4)
    return out


def rpm(found, version, arch):
    machine = "x86_64" if arch == "x86_64" else "aarch64"
    plain = cpio(found)
    packed = gzip.compress(plain, 9, mtime=NOW)
    folders = sorted({"/" + p.rpartition("/")[0] + "/" for p, _, _ in found})
    n = len(found)
    less, equal, by_rpm = 2, 8, 1 << 24
    needs = [("rpmlib(CompressedFileNames)", "3.0.4-1"), ("rpmlib(FileDigests)", "4.6.0-1"), ("rpmlib(PayloadFilesHavePrefix)", "4.0-1")]
    about = header(63, {
        100: (TEXTS, ["C"]),
        1000: (TEXT, "zeph"), 1001: (TEXT, version), 1002: (TEXT, "1"), 1004: (WORDS, SUMMARY), 1005: (WORDS, ABOUT),
        1006: (INT32, NOW), 1007: (TEXT, "localhost"), 1009: (INT32, sum(len(d) for _, d, _ in found)),
        1014: (TEXT, "MIT"), 1016: (WORDS, "Applications/System"), 1020: (TEXT, HOME), 1021: (TEXT, "linux"), 1022: (TEXT, machine),
        1028: (INT32, [len(d) for _, d, _ in found]), 1030: (INT16, [0o100000 | m for _, _, m in found]), 1033: (INT16, [0] * n), 1034: (INT32, [NOW] * n),
        1035: (TEXTS, [hashlib.sha256(d).hexdigest() for _, d, _ in found]), 1036: (TEXTS, [""] * n),
        # 2 marks the documentation, 128 the licence.
        1037: (INT32, [128 if "/licenses/" in p else 0 for p, _, _ in found]),
        1039: (TEXTS, ["root"] * n), 1040: (TEXTS, ["root"] * n), 1044: (TEXT, f"zeph-{version}-1.src.rpm"), 1045: (INT32, [0xFFFFFFFF] * n),
        1047: (TEXTS, ["zeph"]), 1112: (INT32, [equal]), 1113: (TEXTS, [version + "-1"]),
        1048: (INT32, [less | equal | by_rpm] * len(needs)), 1049: (TEXTS, [a for a, _ in needs]), 1050: (TEXTS, [b for _, b in needs]),
        1064: (TEXT, "4.18.0"), 1095: (INT32, [1] * n), 1096: (INT32, list(range(1, n + 1))), 1097: (TEXTS, [""] * n),
        1116: (INT32, [folders.index("/" + p.rpartition("/")[0] + "/") for p, _, _ in found]), 1117: (TEXTS, [p.rpartition("/")[2] for p, _, _ in found]), 1118: (TEXTS, folders),
        1124: (TEXT, "cpio"), 1125: (TEXT, "gzip"), 1126: (TEXT, "9"),
        5011: (INT32, 8), 5046: (TEXTS, ["curl"]), 5047: (TEXTS, [""]), 5048: (INT32, [0]), 5062: (TEXT, "utf-8"),
        5092: (TEXTS, [hashlib.sha256(packed).hexdigest()]), 5093: (INT32, 8),
    })
    check = header(62, {
        269: (TEXT, hashlib.sha1(about).hexdigest()), 273: (TEXT, hashlib.sha256(about).hexdigest()),
        1000: (INT32, len(about) + len(packed)), 1004: (BYTES, hashlib.md5(about + packed).digest()), 1007: (INT32, len(plain)),
    })
    lead = struct.pack(">IBBHH66sHH16s", 0xEDABEEDB, 3, 0, 0, 1 if arch == "x86_64" else 19, f"zeph-{version}-1".encode(), 1, 5, bytes(16))
    return lead + check + bytes(-len(check) % 8) + about + packed


def zipped(found, top):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for path, data, mode in found:
            i = zipfile.ZipInfo(top + path, time.gmtime(NOW)[:6])
            i.compress_type, i.external_attr = zipfile.ZIP_DEFLATED, (0o100000 | mode) << 16
            z.writestr(i, data)
    return out.getvalue()


def main():
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    folder, version, arch, *outputs = sys.argv[1:]
    found = files(folder)
    for path in outputs:
        name = os.path.basename(path)
        if name.endswith(".deb"):
            made = deb(found, version, arch)
        elif name.endswith(".rpm"):
            made = rpm(found, version, arch)
        elif name.endswith(".tar.gz"):
            made = tar(found, name[:-7] + "/")
        elif name.endswith(".zip"):
            made = zipped(found, name[:-4] + "/")
        else:
            sys.exit(f"{name}: no such kind of package")
        with open(path, "wb") as f:
            f.write(made)


if __name__ == "__main__":
    main()
