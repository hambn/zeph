# Zeph

A launcher, search and quick tools for Linux and Windows, in Rust. It has no UI framework and no third-party crates: it speaks to Wayland and D-Bus, or to Windows, itself and draws every pixel on the processor.

## Try it on Linux

```sh
./pack                               # makes the packages, using the Rust kept in .toolchain/
dist/Zeph-Linux-x86_64.AppImage      # opens the app; press Install
```

`./pack` makes four files, for the kind of processor it runs on:

| File | For |
| --- | --- |
| `.AppImage` | Any Linux, for you alone. The one that can update by itself |
| `.deb` | Debian, Ubuntu and what comes from them, for everyone on the computer |
| `.rpm` | Fedora and openSUSE, the same |
| `.tar.gz` | The program alone, to unpack and run anywhere |

There is no Flatpak: its sandbox would keep Zeph from seeing and starting your apps, setting keys and running commands, which is most of what it does.

The AppImage needs nothing else, not even FUSE, so it can be copied to another computer with the same kind of processor. Open it to install, update, repair or remove.

Installed, there are two entries in your menu, both the same program:

- **Zeph**, the app: it installs, sets up, updates and removes, and opens or stops the launcher.
- **Zeph Launcher**, the popup you search with.

Making them takes `python3`; `tools/appimage.py` and `tools/packages.py` write the files.

Installing from the AppImage puts it in `~/Applications`, a link to it at `~/.local/bin/zeph`, plus the two menu entries, an icon and a login entry, for you alone. `zeph setup` and `zeph remove` do the same from a terminal. Installing over an older version keeps the keys, the settings and the history. If you swap the file in `~/Applications` by hand, open the new one once: it takes the place of the one that is gone, so menus and keys work again. Removing gives the keys back. Remove in the app keeps your settings and history; Remove everything deletes the history, the caches and downloaded models and puts the settings and extensions in the trash, unless you keep them in a folder of your own.

A `.deb` or `.rpm` puts the program at `/usr/bin/zeph`. Its keys and settings are still your own, and `zeph remove`, or Remove in the app, takes the package away after asking for your password.

## Try it on Windows

```sh
./pack windows                 # on Linux: makes dist/Zeph-Windows-x86_64.msi and the portable .zip
./pack windows arm64           # the same for ARM
```

Open the `.msi` and answer **Yes**. It needs no administrator, and offers to open the app when it is done; everything else is set there. `msiexec /i Zeph-Windows-x86_64.msi /qn` installs without a question. Windows warns about an unknown publisher, because the file is not signed: **More info**, then **Run anyway**. Opening a newer `.msi` updates Zeph and keeps your keys, settings and history.

The program is in `%LOCALAPPDATA%\Programs\Zeph`, and your settings and everything else it keeps in `%USERPROFILE%\.config\zeph`. In the app, Remove keeps your settings and history, and Remove everything deletes the history, the caches and downloaded models and puts the settings and extensions in the Recycle Bin. Uninstalling from the settings of Windows asks first, then does the same as Remove everything.

The portable `.zip` installs nothing: unpack it and open `zeph.exe`. While the folder `zeph-data` is beside the program, all that Zeph keeps goes in there, so the whole folder can be moved to another place. It is not updated from the app; unpack a newer one over it.

Making them takes `python3` and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) at `.toolchain/mingw`, with the Rust target `x86_64-pc-windows-gnullvm`, or `aarch64-pc-windows-gnullvm` for ARM; `tools/msi.py` and `tools/packages.py` write the files. `tools/icon.py` remakes the icon after the drawing changed.

## Updates

An installed Zeph fetches newer versions from [the releases](https://github.com/hambn/zeph/releases) itself. In the app, under **Updates**:

- **Check** asks for a newer version and shows what is new; **Update** puts it in place. An open window goes on in the new version by itself, on the same page and without closing. On Windows it closes for a moment and opens again.
- **Update by itself**, off until you turn it on, does that without you: the launcher asks every hour, and installs while it is closed. An open window of the app goes on in the new version once you leave it alone for a moment; on Windows, the update waits until that window is closed.
- **Versions** chooses between **Stable**, which is normal, and **Nightly**: made from every change to the app, so there can be several in a day, but less tested and with bugs now and then. Going back to Stable keeps the version you have until a newer stable one is out.

A `.deb` or `.rpm` is updated from the same page, through the package manager and with your password, so not by itself. A `.tar.gz` is replaced by hand.

The models that read pictures have a check of their own on that page, and can also be renewed by themselves, once a day at most. An update of Zeph leaves them as they are.

Keys, settings, history and models stay. What was fetched has to match the SHA-256 that GitHub gives for it, or it is thrown away. The files are not signed, so this trusts GitHub and the account that publishes there. Versions up to 0.7.1 cannot do this: open the newer file once. In versions up to 0.7.4 an open window stays in the old version until it is opened again.

## Commands

| Command | Does |
| --- | --- |
| `zeph` | Opens or closes the launcher, starting it if needed. From a file that is not installed: opens the app |
| `zeph show clipboard` | Opens a tool; any name from the help works. `zeph show maths 2^10` types something as well |
| `zeph settings` | Opens the app; `settings translate` goes to a page |
| `zeph config` | Prints every setting, as a file to start from; `config files` says where yours are |
| `zeph hide`, `zeph quit` | Closes the launcher, or ends it |

## Use it

Type to search apps, then places, then everything else. `?` in an empty field, or F1, explains every action. The button at the left holds every tool, and a tool's name or letter followed by a space goes straight into it: `d monarch`, `translate good morning`, `f report .pdf`.

| Tool | Key | Sign for it on the first page |
| --- | --- | --- |
| Apps | Ctrl+P | |
| Files | Ctrl+F | |
| Clipboard | Ctrl+B | `;` |
| OCR | Ctrl+R | |
| Windows | Ctrl+W | `>` |
| Emoji | Ctrl+E | `:` |
| Translate | Ctrl+T | |
| Dictionary | Ctrl+D | |
| Maths, with graphs | Ctrl+M, Ctrl+G for graphs | `=` |
| Colours | Ctrl+O | |
| Convert | Ctrl+U | |
| Web search | Ctrl+S | |
| Playing: music, videos, podcasts, calls and other sound | Ctrl+N | |
| Library: your own links and texts | Ctrl+L | |
| System Settings | Ctrl+Y | The desktop's own settings pages, read from Plasma, GNOME or Windows, by name, description and keyword |
| Session | Ctrl+Q | |
| Run a command | | `$` |
| Settings | Ctrl+, | |

File search covers the whole computer, hidden files and folders included: on Linux with the drives you mounted, on Windows with every local drive and the Linux systems in WSL that are running. Your own files come first, and among those what you use and changed lately; files of programs and the system follow. Network drives on Windows are left out. Results come in this order: files and folders with that name, what is in a folder with that name ("trips rome" shows what is in Trips/Rome), files with fitting details, files with the words in them.

The default is **Only while in use**. Choose a periodic refresh in Files to let Zeph check for changes while closed and off battery. A configured idle memory limit disables those background refreshes.

Details are what files say about themselves: artist, title, album, year and genre of music and videos, the day a photo was taken, its camera and lens, title, author, subject and keywords of PDFs, office documents and EPUB books. So "bowie heroes" finds a song that is called track07.mp3, and "canon june 2023" the photos of that month. They are read once, and again when a file changes, and stay on this computer. **Search details** turns it off and deletes them.

After that, your words are looked for inside files: texts and code, PDFs, Word, Excel, PowerPoint, LibreOffice texts and EPUB books. Signs count too, so `port=4500`, `don't` or `#include <` find just that, and "words in quotes" have to stand there exactly so. Your own files and the settings of the system, such as `/etc`, are read first. The Files tool goes on with programs and the rest of the system when it found little; caches, the trash and `.git` are only read when you search in one of them, and files in WSL never are. The words you looked for are marked in the line that was found and in the panel. Files are read only while you search, and reading stops as soon as you type on or close the launcher; only the text taken out of documents is kept for the next time. **Search inside files** in the settings limits this to the Files tool or turns it off.

### Local models and recognition

OCR and Speech to text are off by default. Enable either tool in Settings and install its recommended model, or use **Models → Installed** to manage the shared capabilities. **Discover** filters the local catalog as you type. Search explicitly contacts online registries. Curated means included with Zeph’s catalog, not a guarantee about a publisher or a successful test on your device. **Storage** links to the folders and OCR update controls.

- **OCR** reads a selection, pasted image or file. Drag across the text to select it, switch to Original for image overlays, or use More for other actions.
- **Speech to text** runs TinyASR locally. Choose an input, language and pack. Space records or stops. On Linux, `parec` supports microphone and playback streams; `pactl` is needed for discovery. `pw-record` alone supports the default microphone. Windows uses WASAPI for the default microphone or system playback, not per-application capture.
- **Quick dictation:** bind `zeph dictate` to a desktop shortcut. Press it once to record the microphone with Zeph visible, again to finish, copy just that recording and close. Paste into your target field yourself. The former `speech.direct` behavior is disabled; Zeph does not inject speech into whichever window happens to have focus.
- **Read aloud** uses system voices by default. Local neural voices require the Piper speech CLI on PATH (`piper --model ... --config ... --output_file ...`) plus working audio playback. Install and enable a matching voice under Installed. Text goes to the local process on stdin; Zeph deletes its temporary WAV after playback. A different language falls back to the platform voice.

Resources shows launcher memory separately from Settings and tracked indexing/OCR workers. Per-tool allocations are estimates, not extra memory to add to the process total. Linux cgroup limits are optional and default to Unlimited. A low limit can terminate work or Zeph itself. The current cgroup value is read separately from the requested setting.

### Text in pictures

Enable OCR, then turn on **Search text with OCR** in Files. Then words are also found in screenshots and photos (PNG, JPEG, WebP, GIF, BMP), in scanned pages of PDFs, in films (H.264, a picture every few seconds) and in pictures inside documents of Word, Excel, PowerPoint and LibreOffice.

A model reads them. Download the recommended one with a single button, or choose:

| Model | Size | Reads |
| --- | --- | --- |
| Quick, recommended | 6 MB | Languages in Latin letters, and Chinese |
| Exact | 31 MB | The same and Japanese, better with small or blurred text; takes about four times as long |
| Arabic, Cyrillic, Greek, Hindi, Korean, Thai, Tamil, Telugu | 10 to 15 MB each | These, used along with one of the two above |

Vietnamese loses some of its marks, and Hebrew is not read at all. Handwriting is not what they are made for.

They are the PP-OCR models of [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR), under the Apache License 2.0, and come straight from their makers' pages on Hugging Face. Each has to match a SHA-256 that Zeph knows. Zeph runs them itself, on one core of the processor, without any library and without the graphics card.

Every file is read once, and again when it changes: the newest in your own folders first, only while nothing else needs the computer, with a rest after each, and never on battery. A screenshot takes a part of a second, a full page one or two. Meanwhile Zeph takes up to about 60 MB more memory, which goes back when all is read. A search does not look at pictures, only at the text that was read, so it stays as fast as before. That text takes 5 MB at most. Turning it off deletes it.

Ctrl+K, the Menu key or the right mouse button lists the actions for what is selected. → picks another app to open a file with, and Tab goes into a folder.

Several files can be picked at once: click with Ctrl or Shift, or press Shift with the arrows, and Ctrl+A twice for all that were found. Then open, copy or delete them together. Dragging a file, or all that are picked, puts them into another window; Zeph steps out of the way meanwhile, and comes back if nothing takes them.

Shift+Enter looks closer at a picture, a PDF or a video. The wheel with Ctrl, or + and -, zooms; ← and → turn the pages of a PDF, and Page Down goes through them.

Videos play right there, without sound: Space stops and goes on, ← and → jump. That works for H.264, the most common kind, in MP4, MOV and MKV files. Other kinds, such as HEVC (which many phones record), VP9 and AV1, and films that are interlaced or have 10-bit colours show a still picture at most, and Enter opens them in your player. PDFs and videos take memory only while they are open: about 30 MB for a video in Full HD, 110 MB in 4K.

Files and web results can be filtered: the button beside `?` shows how, or type `.pdf`, `> 5 MB` and the like.

## The app

Everything can be switched off, and what is off costs nothing: its shortcut, its rows and its background work go with it. The settings also hold themes, keywords, languages, dictionary and search sources, extensions, setup and updates. All of them are in files you can read, edit and keep with your dotfiles.

### The settings as files

All that Zeph keeps is in one folder, `~/.config/zeph`, also on Windows (`%USERPROFILE%\.config\zeph`):

| Folder | Holds |
| --- | --- |
| `settings` | Your settings, in `settings.jsonc` and any other `.json` or `.jsonc` file you put there |
| `extensions` | The extensions you added |
| `data` | Clipboard history, what Zeph learned, and its lists for searching |
| `models` | Local bundles in `ocr`, `stt` and `tts` folders |

Each can be elsewhere: change it under **Data and files**, and what is in it moves along. `data` and `models` have a `.gitignore` of their own, so the whole folder can be in a repository with your dotfiles.

```jsonc
// settings/settings.jsonc
{
  "look": {
    // Theme
    "theme": "Midnight"
  },
  "keys.open": "Meta+Space",
  "home.never": ["Steam"]
}
```

What you change in the app is written there: only the value, in its place, so your order and your notes stay. A setting that is new gets a short note above it, in `.jsonc` files only. What you write there counts the next time the launcher opens. `zeph config` prints every setting with what it does and what it can be, as a file to start from; `zeph config files` says where yours are and whether there is a mistake in one. With a mistake in a file, Zeph goes on with what it had read before and never writes over it.

Every `.json` and `.jsonc` in the folder is read, by name, and later ones win, so one file or twenty are the same. A setting is changed in the file that has it, and new ones go into `settings.jsonc`. `ZEPH_CONFIG` names another folder for the settings too. Links to files elsewhere are followed and stay links. Shortcuts are in there as well: they are set when Zeph starts, on a new computer too.

The app is an ordinary window. Minimize it, maximize it (the button, or a double click at the top) or drag any edge or corner; a right click at the top has the desktop's window menu. It opens as you left it, at the same size and maximized if it was.

Esc backs out of a menu, a question or a field, and never closes the window: that is the close button, Ctrl+W, Ctrl+Q or Alt+F4. Alt+Left and Alt+Right, or the mouse's side buttons, go back and forward between pages. F1 shows How it works. Text fields select with the mouse, have a right-click menu, and take Ctrl+A, C, X, V, Z and Y. The launcher keeps the size set under Appearance.

The search box (Ctrl+F) finds anything in the app: pages, settings and their values, keys, installing and removing, extensions, the library, data, updates, the guides and things to type. The results take the place of the pages on the left; picking one, with the mouse or the arrows, opens its page and marks it. The search stays until the × or Esc ends it. Either spelling of colour will do. Your files and clipboard history are searched from the launcher.

A little arrow after a name shows that a setting is not as it came, and puts it back. The Reset page, at the end, lists all of those and can put back everything.

- **First page.** What stands on it, on which side, how much of it, and which signs lead where. **Carry on where you were** is off; turned on, Zeph closed in the middle of something opens again with the same tool, words and row, for 5 minutes, an hour or always. Once you opened or copied something, it starts afresh, and so it does after Playing, Windows and Session.
- **Shortcuts.** The key that opens Zeph; then one line for each tool with its key inside Zeph and its key from anywhere, which you change by clicking it; then the keys every tool shares. A tool's key is on its own page too, and a change in one place shows in the other.
- **Appearance.** Style (Glass, Liquid glass, Bubble, Matt, Plasma, Flat), theme, colours and blur; where the window opens, its size, corners and buttons; font and text size.
- **Tools.** Each has a second tab, How it works, with a demo, a short explanation and examples.
- **Resources.** The processor time and memory of Zeph, of each tool, and of other launchers.

The page Zeph is about the program itself:

- **Zeph Launcher.** Open or stop it. **Stay in the background** is on: it opens at once and keeps your clipboard history. Off, it starts when you open it and ends about two seconds after you close it, so it takes nothing in between. If you copied something from it, it waits until something else is copied.
- **Keys.** Record a shortcut for Zeph, or for a single tool on that tool's page. If the key belongs to something else, it asks before taking it.
- **Default launcher.** Takes Meta and the keys of KRunner, or the Windows key and the keys of Windows Search. Turned off, or when Zeph is removed, every key goes back to where it was.
- **Other launchers.** Shows which ones have keys, run or start at login. Stop ends one and keeps it from starting at login, until you allow it again.

Keys are set through Plasma or GNOME. Hyprland, niri and Sway keep theirs in a file of yours, so there Zeph shows the line to add. On Windows, Zeph itself listens for them, so they work while it stays in the background. No key is set until you choose one.

An extension is a folder in `extensions` with a program in any language that prints rows. The Extensions page makes a first one to start from. Extensions run as you, so add only ones you trust.

## Desktops

| Desktop | State |
| --- | --- |
| Plasma 6 | Tested, in a private KWin |
| Hyprland, Noctalia and others with layer-shell | Written for, not tested. Window previews are KWin only |
| GNOME | Uses an ordinary window; that path was tested in KWin, not in GNOME. No blur, so the glass is denser. No window list. Clipboard history sees only what is copied while Zeph has the focus |
| Windows 11 | Tested in a virtual machine, without a real graphics card. Not tested: sleep, brightness, logging out, shutting down, switching user |
| Windows 10 | Not tested |
| ARM processors | Built for Linux and Windows. The tests run there, but nobody has used it on a real one |
| macOS | Not started. A port fills the interfaces in `crates/host`, and has its own folder in `platform`, `sys`, `engine` and `app`, as Linux and Windows do |

Hyprland blurs by rule. The way to write rules changed between versions, so check yours:

```
layerrule = blur, zeph
layerrule = ignorealpha 0.5, zeph

# newer versions
layerrule = blur on, match:namespace zeph
layerrule = ignore_alpha 0.5, match:namespace zeph
```

## Lists that keep themselves up to date

Zeph reads these from the computer when a tool needs them, so they grow with the system's updates:

| What | From |
| --- | --- |
| Emoji and their words | Plasma's emoji list, or Unicode's, on top of a full list inside Zeph that is used alone if neither is there |
| Kinds of files, and the endings offered as filters | The system's MIME database |
| Folders whose files come after yours | The marker files that tools leave in them, besides a few well-known names |
| Short names for web searches, such as `imdb:matrix` | Plasma's web shortcuts |
| Places and countries for times | The time zone files |
| Languages, and the endings of web addresses | `iso-codes` and the zone files' country table |
| Currencies, and which one is yours | The European Central Bank's rates and your region |
| Fonts for other scripts | The fonts installed |

On Windows the same come from Windows: kinds of files from the registry, languages and time zones from its ICU, settings pages from the list its own search uses, tasks from the Control Panel.

## What leaves the computer

Nothing while you type. When you press Enter, a translation goes to MyMemory, which takes about 5,000 characters a day (short texts count twice), and a word to Wiktionary. Currency rates come from the European Central Bank, at most once a day. Tab in Web search asks the search service for results, and the page you rest on is read for its preview, without scripts or cookies. Covers of what is playing come from the address the player gives. GitHub is asked for a newer version of Zeph when you press Check, and every hour if it updates by itself. A model that reads pictures comes from Hugging Face when you press Download, and GitHub is asked whether there are better ones when you press Check, or once a day if they update by themselves. The pictures never leave the computer. Each of these can be switched off, and the services for translation, words and web results can be changed.

Clipboard history and what it learns about your use stay in `~/.config/zeph/data`, readable by you alone. Entries that a password manager marks as secret are not kept.

## Limits

- English only, and no input methods (for Chinese or Japanese, for example).
- Translations, meanings, web results, covers and updates need `curl`, which Windows has.
- Sound from programs that are not media players, and its volume, need `pactl` on Linux.
- On Windows, keys from anywhere don't reach Zeph while a program run as administrator is in front.

## Code

| Crate | Holds |
| --- | --- |
| `sys` | The few calls into libc; for Windows, its COM and registry |
| `paint` | Shapes, glass, fonts, text, SVG, PNG, JPEG, WebP and GIF |
| `pages` | Drawing the pages of PDFs: their fonts, colours and pictures, within limits of time and memory |
| `film` | Playing H.264 videos from MP4 and Matroska files, without sound |
| `ml` | CPU ONNX and OCR, TinyASR streaming recognition, voice metadata and shared model hub |
| `engine` | Search, files, maths, conversion, colours, emoji, clipboard history: everything that needs no window |
| `host` | What the app asks of a desktop (windows, input) and of a system (players, sound, power, keys) |
| `platform` | Those answers, a folder for each system. `linux/` is Wayland and D-Bus: `client/` is the window and its input, `bus/` is D-Bus, `services/` is what Linux desktops share, `desktops/` what KDE, GNOME or Hyprland does its own way. `windows/` has `client/` and `services/` too |
| `app` | The tools and how they look, in the folders below |

| Folder of `app/src` | Holds |
| --- | --- |
| `launcher/` | The popup: its field, list, menus, first page and drawing |
| `control/` | The app: its pages, search and changes to settings |
| `tools/` | A folder for each tool: Clipboard, Maths, Translate and the others |
| `extensions/` | Running what the user adds, which is no tool of Zeph's own |
| `ui/` | What both draw with: styles, icons, text fields, pictures, movement |
| `help/` | The guides and their demos |
| `run/` | The commands, and what the two processes tell each other |
| `on_linux/`, `on_windows/` | Installing, reaching the other process, and the launchers found there |

In `app/src/tools/<name>/`, `mod.rs` says what the tool is and fills the `Tool` trait of `tools/mod.rs`, which is how the shared code reaches it. Beside it are `list.rs` (its rows), `panel.rs` (what stands beside a row), `acts.rs` (what it does), `state.rs` (what it remembers) and `help.rs`, as far as it needs them. A new tool is a folder, a line in `tools/mod.rs` and a `Mode` in `item.rs`. New kinds of rows are also named in `item.rs`, and so are actions that several tools use; those of one tool alone are in its `acts.rs`, which `item.rs` has under one name. The first page (`launcher/home/`, `launcher/rows.rs`) names what it shows.

```sh
./dev cargo build --release        # target/release/zeph, for trying a change
./dev cargo test --workspace
./dev cargo test -p zeph launcher_open_close_budget -- --ignored --test-threads=1 --nocapture
# The optional stream smoke test can unpack files beside their compressed originals.
ZEPH_TEST_STT=/path/to/disposable/model-copy ./dev cargo test -p ml repeated_streams_release_model -- --ignored
target/release/zeph render out.png Ctrl+M '"sin(x), cos(x)'   # a picture, without a desktop
target/release/zeph render out.png --check Down wait:300      # says where a frame differs from one painted anew
ZEPH_TIMES=1 zeph daemon                                  # prints how long frames take
ZEPH_NO_LAYER=1 zeph daemon                               # the window GNOME gets
```

GitHub does the rest, in `.github/workflows/build.yml`: every push to `main` and every pull request is tested, made into all packages, and those are installed and removed again on Debian, Fedora, openSUSE and Windows. The packages can be downloaded from the page of the run. A push to `main` that changes the app is published as a nightly version too, a pre-release named after the last stable one and the number of commits since: `nightly-0.7.3.12`. The newest five are kept. To publish a stable version:

1. Set `version` in `Cargo.toml`, run `./dev cargo check` so that `Cargo.lock` follows, and commit both.
2. Push that commit, then its tag: `git tag v1.2.3 && git push origin main v1.2.3`.

The same workflow then publishes the packages, a `.sha256` beside each, with the commits since the last tag as what is new and `.github/release-notes.md` below them. Keep the names of the files: installed copies look for them. `gh attestation verify FILE --repo hambn/zeph` shows that a file was built there. To try updates without publishing, build with `ZEPH_RELEASES` set to an `https://` address that stands for `https://api.github.com/repos/hambn/zeph`: the app asks it for `/releases/latest`, and on Nightly for the tags and the release of the newest one too. `ZEPH_VERSION=0.7.3.12 ./pack` makes packages with a version of their own.
