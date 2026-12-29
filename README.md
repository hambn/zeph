# Zeph

A launcher, search and quick tools for Linux and Windows.

**[Download the latest version](https://github.com/hambn/zeph/releases/latest)**: the `.AppImage` for Linux, or the `.msi` for Windows. Both are for 64-bit Intel and AMD processors.

| Folder | Holds |
| --- | --- |
| [`apps/desktop`](apps/desktop) | The app, in Rust. Its README covers installing, features and limits |

To build it yourself:

```sh
cd apps/desktop
./pack                         # makes the AppImage, for Linux
dist/Zeph-x86_64.AppImage      # opens its window; press Install
./pack windows                 # makes dist/Zeph-x86_64.msi, for Windows
```

## Licence

[MIT](LICENSE). The data that comes from others is listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
