# Zeph

A launcher, search and quick tools for Linux and Windows.

**[Download the latest version](https://github.com/hambn/zeph/releases/latest)**

| System | Files |
| --- | --- |
| Linux | `.AppImage` for any, `.deb` for Debian and Ubuntu, `.rpm` for Fedora and openSUSE, `.tar.gz` for the program alone |
| Windows 11 | `.msi`, or `-portable.zip` to run it without installing |

`x86_64` is for Intel and AMD processors, `arm64` for ARM ones.

| Folder | Holds |
| --- | --- |
| [`apps/desktop`](apps/desktop) | The app, in Rust. Its README covers installing, features and limits |

To build it yourself:

```sh
cd apps/desktop
./pack                               # makes the packages for Linux
dist/Zeph-Linux-x86_64.AppImage      # opens its window; press Install
./pack windows                       # makes those for Windows
```

## Licence

[MIT](LICENSE). The data that comes from others is listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
