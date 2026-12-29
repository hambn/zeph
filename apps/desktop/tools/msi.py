#!/usr/bin/env python3
"""Makes the installer for Windows, an .msi, from zeph.exe.

It installs for one user and needs no administrator. It asks whether to install,
puts the program in its place, has it set itself up (`zeph setup`) and offers to
open it. With /qn it asks and shows nothing. A newer installer takes the place
of an older one. Taking it away has the program clean up first (`zeph clean`).

Windows shows no questions of an installer when it removes something from its
settings. So the entry there is not the one of Windows, but the one that
`zeph setup` writes, and `zeph uninstall` asks.

An .msi is a compound file, a small file system in one file. It holds a database
of tables, its strings, and a cabinet with the files.

usage: msi.py PROGRAM ICON VERSION x86_64|arm64 OUTPUT
"""
import struct
import sys
import uuid
import zlib

# What all versions of Zeph have in common for Windows. Never change it, or a new version stands beside the old one.
FAMILY = uuid.UUID("7d0c5b0e-2f43-4c0e-9d1b-5e0f8a3c6b71")
PLACE = uuid.uuid5(FAMILY, "component")


def code(u):
    return "{" + str(u).upper() + "}"


# The cabinet

def cabinet(name, data):
    def check(part, seed=0):
        for i in range(0, len(part) - 3, 4):
            seed ^= int.from_bytes(part[i:i + 4], "little")
        rest = part[len(part) & ~3:]
        return seed ^ int.from_bytes(rest, "big")

    blocks = b""
    count = 0
    for at in range(0, len(data), 32768):
        # Each block may refer to what the one before it held.
        z = zlib.compressobj(9, zlib.DEFLATED, -15, 9, zlib.Z_DEFAULT_STRATEGY, *([data[at - 32768:at]] if at else []))
        plain = data[at:at + 32768]
        small = b"CK" + z.compress(plain) + z.flush()
        sizes = struct.pack("<HH", len(small), len(plain))
        blocks += struct.pack("<I", check(sizes, check(small))) + sizes + small
        count += 1
    files = 36 + 8
    entry = struct.pack("<IIHHHH", len(data), 0, 0, (2026 - 1980) << 9 | 1 << 5 | 1, 0, 0x20) + name.encode() + b"\0"
    start = files + len(entry)
    head = b"MSCF" + struct.pack("<IIIIIBBHHHHH", 0, start + len(blocks), 0, files, 0, 3, 1, 1, 1, 0, 1, 0)
    return head + struct.pack("<IHH", start, count, 1) + entry + blocks


# The compound file

FREE, END, FATS, NOTHING = 0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFFFD, 0xFFFFFFFF


def compound(kind, streams):
    """`streams`: a dict of names to bytes, all in the root."""
    small, small_fat, big, fat = b"", [], [], []

    def chain(table, n):
        first = len(table)
        table += [first + i + 1 for i in range(n - 1)] + [END]
        return first

    def store(data):
        n = (len(data) + 511) // 512
        big.append(data.ljust(n * 512, b"\0"))
        return chain(fat, n)

    placed = {}
    for name, data in streams.items():
        if len(data) >= 4096:
            placed[name] = store(data), len(data)
        elif data:
            n = (len(data) + 63) // 64
            placed[name] = chain(small_fat, n), len(data)
            small += data.ljust(n * 64, b"\0")
        else:
            placed[name] = END, 0
    root = (store(small), len(small)) if small else (END, 0)

    # The entries are a tree, sorted by length first. Halving gives a balanced one; what fills the lowest row is red.
    names = sorted(streams, key=lambda n: (len(n.encode("utf-16le")), n.upper()))
    number = {n: i + 1 for i, n in enumerate(names)}
    links = {}
    deepest = len(names).bit_length()

    def tree(part, depth):
        if not part:
            return NOTHING
        m = len(part) // 2
        full = (len(names) + 1).bit_count() == 1
        links[part[m]] = tree(part[:m], depth + 1), tree(part[m + 1:], depth + 1), int(depth < deepest or full)
        return number[part[m]]

    def entry(name, kind, black, left, right, child, clsid, place):
        text = name.encode("utf-16le") + b"\0\0"
        return text.ljust(64, b"\0") + struct.pack("<HBBIII", len(text), kind, black, left, right, child) + clsid + bytes(20) + struct.pack("<IQ", *place)

    listing = entry("Root Entry", 5, 1, NOTHING, NOTHING, tree(names, 1), kind.bytes_le, root)
    for n in names:
        left, right, black = links[n]
        listing += entry(n, 2, black, left, right, NOTHING, bytes(16), placed[n])
    while len(listing) % 512:
        listing += bytes(68) + struct.pack("<III", NOTHING, NOTHING, NOTHING) + bytes(48)
    listing_at = store(listing)
    small_at = store(b"".join(struct.pack("<I", n) for n in small_fat).ljust((len(small_fat) + 127) // 128 * 512, b"\xff")) if small_fat else END

    n = 0
    while n * 128 < len(fat) + n:
        n += 1
    assert n <= 109, "too large for one header"
    fats = list(range(len(fat), len(fat) + n))
    fat += [FATS] * n
    fat += [FREE] * (n * 128 - len(fat))
    head = bytes.fromhex("d0cf11e0a1b11ae1") + bytes(16) + struct.pack("<HHHHH6xIIIIIIIII", 0x3E, 3, 0xFFFE, 9, 6, 0, n, listing_at, 0, 4096, small_at, (len(small_fat) + 127) // 128, END, 0)
    head += struct.pack("<109I", *(fats + [FREE] * (109 - n)))
    return head + b"".join(big) + struct.pack(f"<{len(fat)}I", *fat)


# The database

LETTERS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._"


def stream_name(name, table=False):
    """Two letters go into one, as names in a compound file are short."""
    out, i = "\u4840" if table else "", 0
    while i < len(name):
        a = LETTERS.index(name[i])
        if i + 1 < len(name):
            out += chr(0x3800 + (LETTERS.index(name[i + 1]) << 6) + a)
        else:
            out += chr(0x4800 + a)
        i += 2
    return out


class Database:
    def __init__(self):
        self.strings, self.uses, self.tables, self.streams = {}, [], {}, {}

    def text(self, s):
        if s not in self.strings:
            self.strings[s] = len(self.strings) + 1
            self.uses.append(0)
        self.uses[self.strings[s] - 1] += 1
        return self.strings[s]

    def table(self, name, columns, *rows):
        """Columns as Windows writes them: a letter and a size, large if it may be empty; `*` marks the key."""
        self.tables[name] = [c.split(":") for c in columns.split()], rows

    @staticmethod
    def kind(t):
        key, t = t.startswith("*"), t.lstrip("*")
        size = int(t[1:])
        base = {"s": 0x0D00, "l": 0x0F00, "v": 0x0900, "i": 0x0500 if size == 2 else 0x0100}[t[0].lower()]
        return base | size | (0x1000 if t[0].isupper() else 0) | (0x2000 if key else 0)

    def encode(self, columns, rows):
        done = []
        for row in rows:
            assert len(row) == len(columns), row
            cells = []
            for (_, t), v in zip(columns, row):
                t = t.lstrip("*")
                if t[0] in "vV":
                    cells.append((1, 2))
                elif t[0] in "iI":
                    n = int(t[1:])
                    cells.append((0 if v is None else v + (1 << n * 8 - 1), n))
                else:
                    cells.append((self.text(v) if v else 0, 2))
            done.append(cells)
        keys = sum(t.startswith("*") for _, t in columns)
        done.sort(key=lambda cells: [v for v, _ in cells[:keys]])
        return b"".join(v.to_bytes(n, "little") for column in zip(*done) for v, n in column)

    def all_streams(self, summary):
        names = [("Table", "*s64"), ("Number", "*i2"), ("Name", "s64"), ("Type", "i2")]
        own = [(t, i + 1, n, self.kind(k)) for t, (columns, _) in self.tables.items() for i, (n, k) in enumerate(columns)]
        out = {stream_name(t, True): self.encode(columns, rows) for t, (columns, rows) in self.tables.items() if rows}
        out[stream_name("_Tables", True)] = self.encode([("Name", "*s64")], [(t,) for t in self.tables])
        out[stream_name("_Columns", True)] = self.encode(names, own)
        # Page 1252, then the length and the uses of each.
        out[stream_name("_StringPool", True)] = struct.pack("<HH", 1252, 0) + b"".join(struct.pack("<HH", len(s.encode("cp1252")), n) for s, n in zip(self.strings, self.uses))
        out[stream_name("_StringData", True)] = "".join(self.strings).encode("cp1252")
        out.update((stream_name(n), d) for n, d in self.streams.items())
        out["\x05SummaryInformation"] = summary
        return out


def summary(values):
    """The properties that Windows reads before it opens the database."""
    at, places, body = 8 + 8 * len(values), b"", b""
    for key, v in values:
        places += struct.pack("<II", key, at + len(body))
        if isinstance(v, str):
            t = v.encode("cp1252") + b"\0"
            body += struct.pack("<II", 30, len(t)) + t + bytes(-len(t) % 4)
        else:
            body += struct.pack("<Ii", 2 if key == 1 else 3, v)
    form = uuid.UUID("f29f85e0-4ff9-1068-ab91-08002b27b3d9").bytes_le
    return struct.pack("<HHI16xI", 0xFFFE, 0, 0x00020006, 1) + form + struct.pack("<III", 48, 8 + len(places) + len(body), len(values)) + places + body


# The windows

VISIBLE, ENABLED, SEE_THROUGH = 1, 2, 0x10000
WIDTH, HEIGHT, FOOT = 290, 130, 94


def windows(db, version):
    """What it asks and tells. It looks like the questions of Windows: a white part with the text, and the buttons below it."""
    dialogs, controls, events = [], [], []

    def window(name, title, text, *buttons, kind=1 | 2, more=()):
        """A button: its name, its text, and what it does; the first one is chosen, the last one is Esc."""
        x, row = WIDTH - 10 - 60 * len(buttons), []
        for i, (key, label, does) in enumerate(buttons):
            row.append((name, key, "PushButton", x + 60 * i + 4, FOOT + 10, 56, 17, VISIBLE | ENABLED, None, label))
            events.extend((name, key, *e, n + 1) for n, e in enumerate(does))
        row += more
        # Tab goes round through these.
        for i, c in enumerate(row):
            controls.append((*c, row[(i + 1) % len(row)][1], None))
        controls.extend((name, *c, None, None) for c in [
            ("White", "Bitmap", 0, 0, WIDTH, FOOT, VISIBLE, None, "white.bmp"),
            ("Icon", "Icon", 12, 14, 24, 24, VISIBLE | 0x400000, None, "zeph.ico"),
            ("Title", "Text", 46, 13, WIDTH - 56, 18, VISIBLE | ENABLED | SEE_THROUGH, None, "{\\Title}" + title),
            ("Text", "Text", 46, 36, WIDTH - 60, 40, VISIBLE | ENABLED | SEE_THROUGH, None, text),
            ("Line", "Line", 0, FOOT, WIDTH + 4, 0, VISIBLE, None, None)])
        first, last = (buttons[0][0], buttons[-1][0]) if buttons else ("Title", None)
        dialogs.append((name, 50, 50, WIDTH, HEIGHT, kind, "Zeph", first, first if buttons else None, last))

    leave = ("EndDialog", "Return", "1")
    window("Ask", "[QUESTION]", "[ABOUT]",
           ("Yes", "&Yes", [("[REINSTALL]", "ALL", "Installed"), leave]), ("No", "&No", [("EndDialog", "Exit", "1")]))
    window("Working", "Installing Zeph " + version, "[NOTHING]", kind=1)
    controls.append(("Working", "Bar", "ProgressBar", 46, 58, WIDTH - 64, 10, VISIBLE | 0x10000, None, None, None, None))
    window("Done", "Zeph " + version + " is installed", "You find it in the Start menu.",
           ("Finish", "&Finish", [("DoAction", "Open", "OPEN=1"), leave]),
           more=[("Done", "Open", "CheckBox", 12, FOOT + 10, 120, 17, VISIBLE | ENABLED, "OPEN", "&Open Zeph now")])
    window("Failed", "Zeph could not be installed", "Something went wrong. Try it once more, or restart the computer first.", ("Close", "&Close", [leave]))

    db.table("Dialog", "Dialog:*s72 HCentering:i2 VCentering:i2 Width:i2 Height:i2 Attributes:I4 Title:L128 Control_First:s50 Control_Default:S50 Control_Cancel:S50", *dialogs)
    db.table("Control", "Dialog_:*s72 Control:*s50 Type:s20 X:i2 Y:i2 Width:i2 Height:i2 Attributes:I4 Property:S50 Text:L0 Control_Next:S50 Help:L50", *controls)
    db.table("ControlEvent", "Dialog_:*s72 Control_:*s50 Event:*s50 Argument:*s255 Condition:*S255 Ordering:I2", *events)
    db.table("EventMapping", "Dialog_:*s72 Control_:*s50 Event:*s50 Attribute:s50",
             ("Working", "Bar", "SetProgress", "Progress"), ("Working", "Text", "ActionText", "Text"))
    db.table("CheckBox", "Property:*s72 Value:S64", ("OPEN", "1"))
    # The colour is the blue that titles have in the questions of Windows.
    db.table("TextStyle", "TextStyle:*s72 FaceName:s32 Size:i2 Color:I4 StyleBits:I2", ("Normal", "Segoe UI", 9, None, None), ("Title", "Segoe UI", 12, 0x993300, None))
    db.table("ActionText", "Action:*s72 Description:L64 Template:L128",
             ("End", "Closing Zeph", None), ("RemoveExistingProducts", "Removing the version you have", None), ("InstallFiles", "Putting the program in its place", None), ("Setup", "Setting it up", None))
    white = struct.pack("<2sIHHI", b"BM", 58, 0, 0, 54) + struct.pack("<IiiHHIIiiII", 40, 1, 1, 1, 24, 0, 4, 0, 0, 0, 0) + b"\xff\xff\xff\0"
    db.table("Binary", "Name:*s72 Data:v0", ("white.bmp", None), ("zeph.ico", None))
    return white


def installer(program, icon, version, arch):
    # Windows trusts that two installers with the same code are the same file, so what makes this one counts as well.
    with open(__file__, "rb") as f:
        made = program + f.read()
    product = uuid.uuid5(FAMILY, version + str(zlib.crc32(made)) + str(zlib.adler32(made)))
    db = Database()
    white = windows(db, version)
    stays = "Your settings, keys and history stay as they are."
    here, gone = 'NOT (REMOVE="ALL")', 'REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE'
    db.table("Property", "Property:*s72 Value:l0", *{
        "ProductCode": code(product), "UpgradeCode": code(FAMILY), "ProductName": "Zeph", "ProductVersion": version,
        "ProductLanguage": "1033", "Manufacturer": "Zeph",
        # `zeph setup` lists it among the installed apps, as Windows would remove it without our question.
        "ARPSYSTEMCOMPONENT": "1", "ARPPRODUCTICON": "zeph.ico",
        # Its own files are always written, also over newer ones; no restore point for one program.
        "REINSTALLMODE": "amus", "MSIFASTINSTALL": "1", "SecureCustomProperties": "OLDER;SAME;NEWER;RUNNING",
        # Without this a silent installation restarts the computer by itself when a file was in use.
        "REBOOT": "ReallySuppress",
        # We end what runs ourselves; Windows would wait half a minute for a program that does not close.
        "MSIRESTARTMANAGERCONTROL": "Disable",
        "DefaultUIFont": "Normal", "OPEN": "1", "FOUND": "another version",
        "QUESTION": f"Install Zeph {version}?", "ABOUT": "A launcher with search and quick tools. It is installed for you alone and needs no administrator.",
    }.items())
    db.table("Directory", "Directory:*s72 Directory_Parent:S72 DefaultDir:l255",
             ("TARGETDIR", None, "SourceDir"), ("LocalAppDataFolder", "TARGETDIR", "."), ("ProgramsFolder", "LocalAppDataFolder", "Programs"), ("HOME", "ProgramsFolder", "Zeph"))
    db.table("Component", "Component:*s72 ComponentId:S38 Directory_:s72 Attributes:i2 Condition:S255 KeyPath:S72",
             ("Zeph", code(PLACE), "HOME", 256 + 4, None, "Product"))
    db.table("Feature", "Feature:*s38 Feature_Parent:S38 Title:L64 Description:L255 Display:I2 Level:i2 Directory_:S72 Attributes:i2",
             ("Zeph", None, "Zeph", None, 1, 1, "HOME", 0))
    db.table("FeatureComponents", "Feature_:*s38 Component_:*s72", ("Zeph", "Zeph"))
    db.table("File", "File:*s72 Component_:s72 FileName:l255 FileSize:i4 Version:S72 Language:S20 Attributes:I2 Sequence:i2",
             ("zeph.exe", "Zeph", "zeph.exe", len(program), ".".join((version.split(".") + ["0"])[:4]), "1033", 512, 1))
    db.table("Media", "DiskId:*i2 LastSequence:i2 DiskPrompt:L64 Cabinet:S255 VolumeLabel:S32 Source:S72", (1, 1, None, "#zeph.cab", None, None))
    db.table("Registry", "Registry:*s72 Root:i2 Key:l255 Name:L255 Value:L0 Component_:s72",
             ("Product", 1, "Software\\Zeph", "Product", "[ProductCode]", "Zeph"))
    # 1 is while installing, 2 while removing. Then `zeph clean` deletes the older ones, and not the one that asked and still runs.
    db.table("RemoveFile", "FileKey:*s72 Component_:s72 FileName:L255 DirProperty:s72 InstallMode:i2",
             ("Older", "Zeph", "zeph-old*.exe", "HOME", 1), ("Folder", "Zeph", None, "HOME", 2))
    db.table("Icon", "Name:*s72 Data:v0", ("zeph.ico", None))
    db.table("Upgrade", "UpgradeCode:*s38 VersionMin:*S20 VersionMax:*S20 Language:*S255 Attributes:*i4 Remove:S255 ActionProperty:s72",
             (code(FAMILY), "0.0.0", version, None, 256, None, "OLDER"), (code(FAMILY), version, version, None, 256 + 512, None, "SAME"), (code(FAMILY), version, None, None, 0, None, "NEWER"))
    db.table("AppSearch", "Property:*s72 Signature_:*s72", ("RUNNING", "Installed"), ("LISTED", "Listed"), ("OLD", "Old"), ("NEW", "New"))
    db.table("Signature", "Signature:*s72 FileName:s255 MinVersion:S20 MaxVersion:S20 MinSize:I4 MaxSize:I4 MinDate:I4 MaxDate:I4 Languages:S255",
             ("Installed", "zeph.exe", None, None, None, None, None, None, None))
    db.table("DrLocator", "Signature_:*s72 Parent:*S72 Path:*S255 Depth:I2", ("Installed", None, "[LocalAppDataFolder]Programs\\Zeph", 0))
    # The version that is there: from our own entry, or as Windows lists what came with an installer before 0.8.
    gone_by = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\"
    db.table("RegLocator", "Signature_:*s72 Root:i2 Key:s255 Name:S255 Type:I2",
             ("Listed", 1, gone_by + "Zeph", "DisplayVersion", 2 + 16), ("Old", 2, gone_by + "[OLDER]", "DisplayVersion", 2 + 16), ("New", 2, gone_by + "[NEWER]", "DisplayVersion", 2 + 16))
    # 18 runs an installed file, 50 what a property names; 64 goes on if it fails, 192 does not wait.
    db.table("CustomAction", "Action:*s72 Type:i2 Source:S72 Target:S255 ExtendedType:I4",
             ("End", 50 + 64, "RUNNING", "end", None), ("Clean", 18 + 64, "zeph.exe", "clean", None),
             ("Setup", 18 + 64, "zeph.exe", "setup", None), ("Open", 18 + 192, "zeph.exe", "settings", None),
             # 51 sets a property.
             ("FoundOld", 51, "FOUND", "version [OLD]", None), ("FoundNew", 51, "FOUND", "version [NEW]", None), ("FoundListed", 51, "FOUND", "version [LISTED]", None),
             ("AskUpdate", 51, "QUESTION", f"Update Zeph to {version}?", None), ("TellUpdate", 51, "ABOUT", "You have [FOUND]. " + stays, None),
             ("AskBack", 51, "QUESTION", f"Go back to Zeph {version}?", None), ("TellBack", 51, "ABOUT", "You have [FOUND], which is newer. " + stays, None),
             ("AskAgain", 51, "QUESTION", f"Install Zeph {version} again?", None), ("TellAgain", 51, "ABOUT", "You have this version already. Installing it again repairs the program. " + stays, None))
    steps = "Action:*s72 Condition:S255 Sequence:I2"
    db.table("InstallExecuteSequence", steps,
             ("FindRelatedProducts", None, 25), ("AppSearch", None, 50), ("CostInitialize", None, 800), ("FileCost", None, 900), ("CostFinalize", None, 1000),
             # Before Windows looks whether a file is in use, so that it asks nobody to close anything.
             ("Clean", gone, 1310), ("End", "RUNNING", 1320),
             ("InstallValidate", None, 1400), ("RemoveExistingProducts", None, 1450), ("InstallInitialize", None, 1500), ("ProcessComponents", None, 1600),
             ("UnpublishFeatures", None, 1800), ("RemoveRegistryValues", None, 2600), ("RemoveFiles", None, 3500), ("InstallFiles", None, 4000),
             ("WriteRegistryValues", None, 5000), ("RegisterUser", None, 6000), ("RegisterProduct", None, 6100), ("PublishFeatures", None, 6300),
             ("PublishProduct", None, 6400), ("InstallFinalize", None, 6600), ("Setup", here, 6610))
    # What was set up without an installer has only our own entry.
    # Windows compares three parts of a version. The fourth, of a nightly one, is only in our entry.
    again, back = f'(Installed OR (SAME AND NOT LISTED) OR (LISTED="{version}" AND NOT OLDER AND NOT NEWER))', "NEWER"
    update = f"(OLDER OR LISTED) AND NOT NEWER AND NOT {again}"
    db.table("InstallUISequence", steps,
             ("FindRelatedProducts", None, 25), ("AppSearch", None, 50), ("CostInitialize", None, 800), ("FileCost", None, 900), ("CostFinalize", None, 1000),
             ("FoundOld", "OLD", 1010), ("FoundNew", "NEW", 1011), ("FoundListed", "LISTED", 1012),
             ("AskUpdate", update, 1020), ("TellUpdate", update, 1021), ("AskBack", back, 1022), ("TellBack", back, 1023), ("AskAgain", again, 1024), ("TellAgain", again, 1025),
             # Below zero: how it ended.
             ("Ask", here, 1100), ("Working", here, 1200), ("ExecuteAction", None, 1300), ("Done", here, -1), ("Failed", here, -3))
    db.streams = {"zeph.cab": cabinet("zeph.exe", program), "Icon.zeph.ico": icon, "Binary.zeph.ico": icon, "Binary.white.bmp": white}
    # Page 1252, packed and without an administrator (2 + 8).
    about = summary([(1, 1252), (2, "Installation Database"), (3, "Zeph " + version), (4, "Zeph"), (5, "Installer"), (6, "Installs Zeph for you alone"),
                     (7, {"x86_64": "x64", "arm64": "Arm64"}[arch] + ";1033"), (9, code(uuid.uuid5(product, "package"))), (14, 500), (15, 10), (18, "msi.py"), (19, 2)])
    return compound(uuid.UUID("000c1084-0000-0000-c000-000000000046"), db.all_streams(about))


if __name__ == "__main__":
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    program, icon = (open(p, "rb").read() for p in sys.argv[1:3])
    with open(sys.argv[5], "wb") as f:
        f.write(installer(program, icon, sys.argv[3], sys.argv[4]))
