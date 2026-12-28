<h1 align="center">ViewZero</h1>

<div align="center">

<img src="assets/viewzero.svg" width="96" alt="ViewZero logo">

![Language: Rust](https://img.shields.io/badge/Language-Rust-B7410E?style=flat-square) ![Platforms: Windows, Linux, macOS](https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS-0078D6?style=flat-square) ![Licence: Source available](https://img.shields.io/badge/Licence-Source%20available-8052EF?style=flat-square)

*A lightweight browser written in Rust, focused on performance and security.*

**Developed by [Murat Mehmeti — infinite667](https://github.com/infinite667)**

[**Download the latest version**](https://github.com/infinite667/ViewZero/releases/latest)

<img src="docs/home.jpg" width="820" alt="The ViewZero home screen">

</div>

---

## Table of Contents

- [Overview](#overview)
- [Project Details](#project-details)
- [Features](#features)
- [Comparison](#comparison)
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

It focuses on three things: performance, privacy and low use of resources. On our test PC the Windows home screen opened in 0.08 seconds and used about 4 MB of memory. The web engine starts when you need it, and tabs you leave alone go to sleep.

---

## Project Details

| Property | Description |
|---|---|
| Project | ViewZero |
| Developer and Publisher | Murat Mehmeti |
| Type | Web browser |
| Programming Language | Rust |
| Platforms | Windows, Linux, macOS |
| Setup Size | 4.0 MB on Windows |
| Ad Blocking | EasyList, EasyPrivacy and ViewZero's own rules, no adverts in YouTube videos on Windows and Linux |
| Updates | From GitHub, after asking you (Windows and Linux) |
| Licence | Source available |
| Status | Early version |

---

## Features

| Feature | Description |
|---|---|
| Ad and Tracker Blocking | Blocks known ad and tracking addresses |
| Fingerprint Protection | Makes your PC hard to recognise without cookies, and tells sites not to sell your data (Windows) |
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
| Local Files | Opens web pages, PDF files, pictures, text and videos from your PC |
| Page Recording | Records the page as a video |
| Translation | Translates pages into your language on your own PC. No text is sent anywhere |
| Reading Mode | Shows only the article, with your text size and colours |
| Vertical Tabs | Shows the tabs as a list at the side instead of at the top |
| Sleeping Tabs | Frees memory from tabs you do not use |
| Bookmarks and History | Kept on your PC only, encrypted on Windows and Linux |

---

## Comparison

We tested ViewZero beside Chrome, Brave and Firefox on one Windows 11 PC on 25 December 2026. Rows marked with * are from 23 December. Lower is better, except for the ad-blocking tests.

| Measurement | ViewZero | Chrome | Brave | Firefox |
|---|---:|---:|---:|---:|
| Start page ready | **0.08 s** | 0.54 s | 1.71 s | 1.05 s |
| Window on the screen | **0.07 s** | 0.24 s | 0.27 s | 0.22 s |
| Ad-blocking tests, average | **96%** | 6% | 72% | 8% |
| Simple page visible * | **0.41 s** | 0.43 s | 1.03 s | 0.82 s |
| Install time * | **0.2 s** | 16.8 s | Not measured | 24.6 s |
| Setup file | **4.0 MB** | 167.3 MB | 167.6 MB | 92.9 MB |
| Space on the disk | **8.2 MB** | 518 MB | 551 MB | 362 MB |
| Memory, home screen | **4 MB** | 301 MB | 365 MB | 701 MB |
| Memory, Wikipedia article | **266 MB** | 300 MB | 356 MB | 706 MB |
| Memory, news site * | **358 MB** | 429 MB | 459 MB | 856 MB |

ViewZero is this small because it uses Microsoft WebView2, the web engine that Windows 11 already has. WebView2 takes about 658 MB, which is not counted in "Space on the disk". Its memory is counted as soon as it runs. On the home screen it has not started yet, because ViewZero starts it when you open the first website.

✓ means built in, without an extension. ✗ means not built in.

| Feature | ViewZero | Chrome | Brave | Firefox |
|---|:---:|:---:|:---:|:---:|
| Blocks ads from the start | ✓ | ✗ | ✓ | ✗ Trackers only |
| Downloads torrents | ✓ | ✗ | ✗ | ✗ |
| Records a page as video | ✓ | ✗ | ✗ | ✗ |
| Encrypts history on the disk | ✓ | ✗ | ✗ | ✗ |
| Own master password for saved logins | ✓ | ✗ Windows Hello | ✗ Windows Hello | ✓ If turned on |
| Sends no usage reports to its maker | ✓ The web engine is from Microsoft | ✗ Can turn off | ✗ Can turn off | ✗ Can turn off |
| Setup under 10 MB | ✓ | ✗ | ✗ | ✗ |
| Saves a screenshot of the page | ✓ | ✗ | ✓ If turned on | ✓ |
| Chrome extensions | ✓ Most | ✓ | ✓ | ✗ Has its own |
| Translates pages | ✓ On your PC | ✓ | ✓ | ✓ |
| Vertical tabs | ✓ | ✓ | ✓ | ✓ |
| Reading mode | ✓ | ✓ | ✓ | ✓ |
| Profiles | ✓ | ✓ | ✓ | ✓ |
| Guest window | ✓ | ✓ | ✓ | ✗ |
| Tab groups | ✓ | ✓ | ✓ | ✓ |
| Asks before a site reaches your local network | ✓ | ✓ | ✓ | ✓ |
| Private window | ✓ | ✓ | ✓ | ✓ |

<details>
<summary>How it was tested</summary>

- PC: AMD Ryzen 5 5600H, 14 GB of memory, no antivirus active.
- Versions: ViewZero 0.5.6 (0.4.7 in the rows marked with *), Chrome 159.0.8154.113, Brave 1.101.68, Firefox 162.0.2, each with a new, empty profile.
- Start page ready and window on the screen: read from the screen itself, middle of 8 starts, with large windows. All browsers had been started before. ViewZero shows its finished start page at once, the others first show an empty window.
- Ad-blocking tests: average of the scores of adblock.turtlecute.org (98, 7, 63 and 7), superadblocktest.com (89, 12, 67 and 13) and adblockbench.com (100, 0, 86 and 4), with the standard settings of each browser, after the block lists had been loaded. The scores can change a little from run to run.
- Simple page visible: middle of 5 starts. The page was stored on the same PC.
- Memory is the private memory of all processes, including WebView2 for ViewZero. Home screen: one run, 10 seconds after the start. Websites: average of 2 runs. News sites change, so expect other numbers on other days.
- Installs ran from full offline setups without windows. The ViewZero setup was timed with a test build that skips the shortcuts and the Windows registration. Brave was already on the PC, so its install was not timed. Its space on the disk is that of the unpacked version.

</details>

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
| Opens files from your PC, such as HTML and PDF | ✓ | ✓ | |
| Full EasyList and EasyPrivacy | ✓ | ✓ | |
| Downloads | ✓ | ✓ | |
| Delete data by time or on exit | ✓ | Cookies only all at once | |
| Passwords | ✓ | ✓ | |
| Tab groups | ✓ | ✓ | |
| Import from other browsers | ✓ | ✓ | |
| Translation and reading mode | ✓ | ✓ | |
| Vertical tabs | ✓ | ✓ | |
| Extensions | ✓ | Some | |
| Torrents | ✓ | ✓ | |
| Updates inside the browser | ✓ | ✓ | |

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

ViewZero for Windows and Linux can use Chrome extensions. The Linux web engine has no support for them, so ViewZero runs them itself there and fewer of them work.

1. Press the puzzle button beside the address bar, then "Open Extension Store".
2. Open the page of an extension.
3. Press "Add to ViewZero" on its page.
4. Read what the extension can access, then press "Add extension".

The same page turns extensions on and off, opens them, looks for updates and removes them. Extensions do not run in private windows. The web engine lacks some parts of Chrome, so not every extension works.

## Passwords

ViewZero for Windows and Linux can save your passwords. Choose a master password once, in the Vault. The padlock button beside the menu opens it, and it has a section in Settings. After a sign-in ViewZero asks whether to save it. Next time a small prompt offers to fill it in. Each profile has its own Vault.

- AES-256-GCM encrypts the passwords. Quantum computers are not expected to break 256-bit keys.
- Argon2id turns the master password into a key. Each guess costs 256 MB of memory and about a second.
- On Windows, the file is also tied to your account. A backup opens on another PC with the master password.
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
| Ad Blocking | adblock-rust | adblock-rust and WebKit content rules | WebKit content rules |
| Torrents | librqbit, in a program of its own | The same | |

---

## Privacy and Security

- ViewZero has no account and sends no data about you to its developer.
- Searches you type in the address bar go to your search engine to get suggestions. Addresses do not, and private windows never send any. Turn it off in Privacy.
- History and bookmarks stay on your PC. On Windows they are encrypted for your account, so another account or a copy of the files cannot read them. A program that runs in your own account could. On Linux they are encrypted while ViewZero is closed. On macOS they are not encrypted.
- Translation runs on your PC. Mozilla's server sees which languages you download, but never a page or its address.
- Profiles exist only on your PC. There is no sync between devices.
- ViewZero for Windows and Linux remembers what each site may use, and you can change it at the left end of the address. On macOS, permissions last until the window closes.
- An update installs only after you agree, and only if the file matches the checksum on GitHub.
- A torrent never overwrites your files, and unsafe file names are refused.

---

## Limitations

- ViewZero is an early version. For sensitive work, use a browser with a longer record.
- Some ads can still appear, above all those that come from the site itself.
- The macOS version has fewer features and does not update itself. On Linux, downloads can be cancelled but not paused.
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

## Support ViewZero

ViewZero is free. If you like it, you can [donate with PayPal](https://www.paypal.com/paypalme/muratox667). You get nothing extra for it, and everything keeps working without it.

---

## Developer

<div align="center">

### Murat Mehmeti

[![GitHub](https://img.shields.io/badge/GITHUB-INFINITE667-181717?style=for-the-badge&logo=github&logoColor=white&labelColor=555555)](https://github.com/infinite667)

## Contributor

<div align="center">

### Sara Neziri

[![GitHub](https://img.shields.io/badge/GITHUB-SARA--NEZIRI--DEV-181717?style=for-the-badge&logo=github&logoColor=white&labelColor=555555)](https://github.com/sara-neziri-dev)

</div>
