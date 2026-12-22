<div align="center">

<img src="assets/viewzero.svg" width="96" alt="ViewZero logo">

# ViewZero

**A small, fast browser that keeps ads and trackers out.**

Made in Rust by [Murat Mehmeti](https://github.com/infinite667), for Windows, Linux and macOS.

[**Download**](https://github.com/infinite667/ViewZero/releases/latest) · [What it does](#what-it-does) · [Shortcuts](#shortcuts) · [Details](docs/DETAILS.md)

<img src="docs/home.jpg" width="820" alt="The ViewZero home screen">

</div>

## Why ViewZero

- **Light.** The Windows setup is 6.3 MB. On our test PC the home screen opened in 0.2 seconds and used 3.4 MB of memory. The web engine starts when you need it, and tabs you leave alone go to sleep.
- **Private.** Ads and trackers are blocked from the first page on. No account, and no data about you is sent to us.
- **Yours to decide.** ViewZero asks before a site uses your camera, before it opens a page without encryption, and before it updates.

## What it does

| | Windows | Linux | macOS |
| --- | :---: | :---: | :---: |
| Blocks ads and trackers by address | ✓ | ✓ | ✓ |
| Stops pages that swap your tab for an ad | ✓ | ✓ | ✓ |
| Tries HTTPS first and warns when a site has none | ✓ | ✓ | ✓ |
| Asks before a site uses your camera or microphone | ✓ | ✓ | ✓ |
| Private windows | ✓ | ✓ | ✓ |
| Screenshots and page recording | ✓ | ✓ ¹ | ✓ ² |
| Bookmarks, and reopening closed tabs | ✓ | ✓ | ✓ |
| Full EasyList and EasyPrivacy, updated automatically | ✓ | | |
| Torrents: click a magnet link and choose | ✓ | | |
| Downloads, with pause and resume | ✓ | | |
| Updates itself after asking you | ✓ | | |

¹ Recordings have no sound. ² Recording needs macOS 15.

<div align="center">
<img src="docs/torrent.png" width="460" alt="ViewZero asks whether to download a torrent">
</div>

## Install

| System | File | How |
| --- | --- | --- |
| Windows 10 and 11 (x64) | `ViewZero-Setup.exe` | Run it. |
| Ubuntu 22.04+, Debian 12+ (x64) | `viewzero_…_amd64.deb` | `sudo apt install ./viewzero_*_amd64.deb` |
| macOS 12.3+ (Apple and Intel) | `ViewZero_…_mac.zip` | Unzip it and move ViewZero to Applications. |

All files are on the [releases page](https://github.com/infinite667/ViewZero/releases/latest), with their checksums in `SHA256SUMS.txt`.

ViewZero is not signed yet. Windows may show a SmartScreen warning. macOS blocks the first start: allow it under System Settings, Privacy & Security, Open Anyway.

## Shortcuts

These are for Windows.

| | |
| --- | --- |
| **Ctrl+L** | Address or search |
| **Ctrl+T**, **Ctrl+W**, **Ctrl+Shift+T** | New tab, close tab, reopen tab |
| **Ctrl+N**, **Ctrl+Shift+N** | New window, private window |
| **Ctrl+J**, **Ctrl+H**, **Ctrl+Shift+B** | Downloads, history, bookmarks |
| **Ctrl+D** | Bookmark this page |
| **Ctrl+Shift+S**, **Ctrl+Shift+E** | Screenshot, start or stop recording |
| **Ctrl+F**, **Ctrl+P**, **F11** | Find, print, full screen |
| **Ctrl+U**, **Ctrl+Shift+J**, **F12** | Page source, console, developer tools |
| **Ctrl+comma**, **Ctrl+Shift+Delete** | Settings, clear browsing data |

## Good to know

ViewZero is an early version. For sensitive work, use a browser with a longer record until ViewZero has had more testing and review. [Details](docs/DETAILS.md) explains how each part behaves, what is stored on your PC, and how to build it.

## Licence

You can read the code and use the official releases for free. You may not copy the code, build on it or share your own version without permission. See the [licence](LICENSE).

ViewZero uses open source parts with their own licences, listed in [NOTICE.txt](NOTICE.txt) and [torrent/LICENSES.txt](torrent/LICENSES.txt).
