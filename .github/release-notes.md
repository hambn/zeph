
## Which file is mine?

| System | File | How |
| --- | --- | --- |
| Any Linux | `.AppImage` | Make it executable, open it and press **Install**. It can update itself |
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./Zeph-Linux-x86_64.deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./Zeph-Linux-x86_64.rpm`, or `sudo zypper install --allow-unsigned-rpm` and the file |
| Any Linux, only the program | `.tar.gz` | Unpack it and run `zeph` |
| Windows 11 | `.msi` | Open it and answer **Yes**. It can update itself |
| Windows 11, nothing installed | `-portable.zip` | Unpack it and open `zeph.exe`. Settings and history stay in its folder |

`x86_64` is for Intel and AMD processors, `arm64` for ARM ones. The Windows files are not signed, so Windows warns first: **More info**, then **Run anyway**.

Each file has a `.sha256` beside it, for `sha256sum -c`.
