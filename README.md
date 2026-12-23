<h1 align="center">ViewZero</h1>

<div align="center">

<img src="assets/viewzero.svg" width="96" alt="ViewZero logo">

![Language: Rust](https://img.shields.io/badge/Language-Rust-B7410E?style=flat-square) ![Platforms: Windows, Linux, macOS](https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS-0078D6?style=flat-square) ![Licence: Source available](https://img.shields.io/badge/Licence-Source%20available-8052EF?style=flat-square)

*A lightweight browser that blocks ads and trackers.*

**Developed by [Murat Mehmeti — infinite667](https://github.com/infinite667)**

[**Download the latest version**](https://github.com/infinite667/ViewZero/releases/latest)

<img src="docs/home.jpg" width="820" alt="The ViewZero home screen">

</div>

---

## Table of Contents

- [Overview](#overview)
- [Project Details](#project-details)
- [Features](#features)
- [Platform Support](#platform-support)
- [Installation](#installation)
- [Extensions](#extensions)
- [Passwords](#passwords)
- [Torrents](#torrents)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [Architecture](#architecture)
- [Privacy and Security](#privacy-and-security)
- [Limitations](#limitations)
- [Building](#building)
- [Licence](#licence)
- [Developer](#developer)

---

## Overview

**ViewZero** is a small browser written in Rust. It uses the web engine of your system instead of bringing its own, so it stays light.

It focuses on three things: performance, privacy and low use of resources. On our test PC the Windows home screen opened in 0.2 seconds and used 3.4 MB of memory. The web engine starts when you need it, and tabs you leave alone go to sleep.

---

## Project Details

| Property | Description |
|---|---|
| Project | ViewZero |
| Developer and Publisher | Murat Mehmeti |
| Type | Web browser |
| Programming Language | Rust |
| Platforms | Windows, Linux, macOS |
| Setup Size | 6.4 MB on Windows |
| Ad Blocking | EasyList, EasyPrivacy and ViewZero's own rules |
| Updates | From GitHub, after asking you (Windows) |
| Licence | Source available |
| Status | Early version |

---

## Features

| Feature | Description |
|---|---|
| Ad and Tracker Blocking | Blocks known ad and tracking addresses |
| Tab Protection | Stops a page from turning your tab into an ad |
| HTTPS First | Tries the secure address first and warns when a site has none |
| Profiles | Separate history, bookmarks, Vault and settings for work, school or other people |
| Passwords | Saves them encrypted behind a master password and suggests them when you sign in |
| Tab Groups | Named, coloured groups that fold, with pinned and muted tabs |
| Import | Brings bookmarks and history from Brave, Chrome, Edge, Vivaldi, Opera and Firefox |
| Site Permissions | Asks before a site uses your camera or microphone, and lets you decide for each site |
| Clear browsing data | Deletes history, cookies, cache and more by time, or on every exit |
| What's new | Lists the changes of every version you skipped after an update |
| Suggestions | Shows history, bookmarks and searches as you type an address |
| Extensions | Adds Chrome extensions from the Chrome Web Store |
| Torrents | Asks what to do with a magnet link, and can download it |
| Private and Guest Windows | Keep no history. A guest window also shows nothing of yours |
| Screenshots | Saves the page as a picture |
| Page Recording | Records the page as a video |
| Translation | Translates pages into your language on your own PC. No text is sent anywhere |
| Reading Mode | Shows only the article, with your text size and colours |
| Vertical Tabs | Shows the tabs as a list at the side instead of at the top |
| Sleeping Tabs | Frees memory from tabs you do not use |
| Bookmarks and History | Kept on your PC only, encrypted on Windows |

---

## Platform Support

| Feature | Windows | Linux | macOS |
|---|:---:|:---:|:---:|
| Blocking by address | ✓ | ✓ | ✓ |
| Tab protection | ✓ | ✓ | ✓ |
| HTTPS first | ✓ | ✓ | ✓ |
| Camera and microphone questions | ✓ | ✓ | ✓ |
| Private windows | ✓ | ✓ | ✓ |
| Bookmarks and reopening tabs | ✓ | ✓ | ✓ |
| Screenshots | ✓ | ✓ | ✓ |
| Page recording | ✓ | Without sound | macOS 15 or newer |
| Full EasyList and EasyPrivacy | ✓ | | |
| Downloads | ✓ | | |
| Delete data by time or on exit | ✓ | | |
| Passwords | ✓ | | |
| Tab groups | ✓ | | |
| Import from other browsers | ✓ | | |
| Translation and reading mode | ✓ | | |
| Vertical tabs | ✓ | | |
| Extensions | ✓ | | |
| Torrents | ✓ | | |
| Updates inside the browser | ✓ | | |

---

## Installation

| System | File | How |
|---|---|---|
| Windows 10 and 11 (x64) | `ViewZero-Setup.exe` | Run it |
| Ubuntu 22.04+, Debian 12+ (x64) | `viewzero_…_amd64.deb` | `sudo apt install ./viewzero_*_amd64.deb` |
| macOS 12.3+ (Apple and Intel) | `ViewZero_…_mac.zip` | Unzip it and move ViewZero to Applications |

All files are on the [releases page](https://github.com/infinite667/ViewZero/releases/latest). `SHA256SUMS.txt` lists their checksums.

ViewZero is not signed:

- **Windows** may show a SmartScreen warning.
- **macOS** blocks the first start. Allow it under System Settings, Privacy & Security, Open Anyway.

---

## Extensions

ViewZero for Windows can use Chrome extensions.

1. Press the puzzle button beside the address bar, then "Open Extension Store".
2. Open the page of an extension.
3. Press "Add to ViewZero" on its page.
4. Read what the extension can access, then press "Add extension".

The same page turns extensions on and off, opens them, looks for updates and removes them. Extensions do not run in private windows. The web engine lacks some parts of Chrome, so not every extension works.

## Passwords

ViewZero for Windows can save your passwords. Choose a master password once, in the Vault. The padlock button beside the menu opens it, and it has a section in Settings. After a sign-in ViewZero asks whether to save it. Next time a small prompt offers to fill it in. Each profile has its own Vault.

- AES-256-GCM encrypts the passwords. Quantum computers are not expected to break 256-bit keys.
- Argon2id turns the master password into a key. Each guess costs 256 MB of memory and about a second.
- The file is also tied to your Windows account. A backup opens on another PC with the master password.
- Nobody can recover a forgotten master password.

## Torrents

<div align="center">
<img src="docs/torrent.png" width="460" alt="ViewZero asks whether to download a torrent">
</div>

1. Click a magnet link, or download a `.torrent` file.
2. Choose **Yes** to download it with ViewZero. The files go to `Downloads\ViewZero torrents`, in a folder of their own.
3. Choose **No** to open it in another torrent app, if you have one.

The Torrents page shows the progress. You can pause a torrent, cancel it, or resume it after closing ViewZero.

Others who share a torrent can see your IP address, as with every torrent app. ViewZero does not upload, so some torrents may be slower. Only download what you are allowed to.

---

## Keyboard Shortcuts

These are for Windows.

| Action | Shortcut |
|---|---|
| Address or search | Ctrl+L |
| New tab, close tab, reopen tab | Ctrl+T, Ctrl+W, Ctrl+Shift+T |
| New window, private window | Ctrl+N, Ctrl+Shift+N |
| Downloads, history, bookmarks | Ctrl+J, Ctrl+H, Ctrl+Shift+B |
| Bookmark this page | Ctrl+D |
| Screenshot, start or stop recording | Ctrl+Shift+S, Ctrl+Shift+E |
| Find, print, full screen | Ctrl+F, Ctrl+P, F11 |
| Reading mode | F9 |
| Page source, console, developer tools | Ctrl+U, Ctrl+Shift+J, F12 |
| Settings, clear browsing data | Ctrl+comma, Ctrl+Shift+Delete |

---

## Architecture

| Layer | Windows | Linux | macOS |
|---|---|---|---|
| Interface | Win32 and GDI+ | GTK 3 | AppKit |
| Web Engine | Microsoft WebView2 | WebKitGTK | WebKit |
| Ad Blocking | adblock-rust | WebKit content rules | WebKit content rules |
| Torrents | librqbit, in a program of its own | | |

---

## Privacy and Security

- ViewZero has no account and sends no data about you to its developer.
- Searches you type in the address bar go to your search engine to get suggestions. Addresses do not, and private windows never send any. Turn it off in Privacy.
- History and bookmarks stay on your PC. On Windows they are encrypted for your account, so another account or a copy of the files cannot read them. A program that runs in your own account could. On Linux and macOS they are not encrypted.
- Translation runs on your PC. Mozilla's server sees which languages you download, but never a page or its address.
- Profiles exist only on your PC. There is no sync.
- ViewZero for Windows remembers what each site may use, and you can change it at the left end of the address. On Linux and macOS, permissions last until the window closes.
- An update installs only after you agree, and only if the file matches the checksum on GitHub.
- A torrent never overwrites your files, and unsafe file names are refused.

---

## Limitations

- ViewZero is an early version. For sensitive work, use a browser with a longer record.
- Some ads can still appear, above all those that come from the site itself.
- The Linux and macOS versions have fewer features and do not update themselves.
- The files are not signed.
- A translation is made by a computer and can be wrong. Check important text in the original.

---

## Building

[Details](docs/DETAILS.md) explains how to build and test ViewZero, and how each part behaves.

---

## Licence

You can read the code and use the official releases for free. You may not copy the code, build on it or share your own version without permission. See the [licence](LICENSE).

ViewZero uses open source parts with their own licences. They are listed in [NOTICE.txt](NOTICE.txt) and [torrent/LICENSES.txt](torrent/LICENSES.txt).

---

## Developer

<div align="center">

### Murat Mehmeti

[![GitHub](https://img.shields.io/badge/GITHUB-INFINITE667-181717?style=for-the-badge&logo=github&logoColor=white&labelColor=555555)](https://github.com/infinite667)

</div>
