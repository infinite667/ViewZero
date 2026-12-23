# ViewZero in detail

How ViewZero behaves, and how to build it. The [README](../README.md) has the short version.

## About the Windows version

It is a lightweight Windows x64 browser. It uses native Rust, Win32 and GDI+ controls with Microsoft's WebView2 engine. The Windows setup installs for the current user. The optional shortcuts and uninstaller leave the browser profile in place. Microsoft Evergreen WebView2 is a separate, shared dependency. If it is missing, setup downloads Microsoft's bootstrapper, checks that Microsoft signed it, and runs it.

## Windows controls

| Action | Shortcut |
| --- | --- |
| Address or Google search | Ctrl+L |
| New tab, close tab, next tab | Ctrl+T, Ctrl+W, Ctrl+Tab |
| Reopen a closed tab | Ctrl+Shift+T |
| Full screen | F11 |
| Screenshot, start or stop recording | Ctrl+Shift+S, Ctrl+Shift+E |
| Page source, console, developer tools | Ctrl+U, Ctrl+Shift+J, F12 |
| New window or private window | Ctrl+N, Ctrl+Shift+N |
| Download manager | Ctrl+J |
| History | Ctrl+H |
| Toggle a bookmark, open bookmarks | Ctrl+D, Ctrl+Shift+B |
| Print or find within a focused web page | Ctrl+P, Ctrl+F |
| Zoom in, out, reset | Ctrl+plus, Ctrl+minus, Ctrl+0 |
| Settings | Ctrl+comma |
| Clear active profile data | Ctrl+Shift+Delete |

Open the shield beside the address bar to see blocked requests grouped by hostname and resource type. Click On to pause filtering for that hostname across this window and reload. Click Off to resume. Select Shields in Settings to see the list versions or update them. The filter list status and per-page count describe ViewZero's filtering. WebView2 may block additional resources independently.

Type while the History, Bookmarks or Downloads panel is open to filter entries. Press Backspace to revise the query and Escape to close the panel. The × next to an entry removes the record only. "Open in folder" shows a finished file in its folder. The Downloads folder button opens the Windows Downloads folder. Files saved elsewhere remain at their chosen paths.

## Performance and privacy

- The home screen uses the built-in mountain image or a solid background. Typing starts the web engine locally by default. You can disable this in Performance. A plain domain uses HTTPS. Explicit HTTP is supported with a warning.
- The memory indicator samples private committed memory in the app and accessible WebView2 processes. Shared engine processes may include other windows. Inactive tabs request suspension. Unloading background tabs releases their views and loses unsaved page state.
- Tab restore is optional. It saves up to 60 distinct addresses from the last normal window closed. Only the first is loaded immediately. Clearing profile data turns off restore and clears the saved list. Browser data lives under `%LOCALAPPDATA%\ViewZero`. The local history database contains unencrypted addresses. It is not a secure vault.
- Tabs unused for 30 minutes unload, unless they play audio or hold typed text in the main page. Text typed inside an embedded frame is not detected.
- HTTP addresses are tried over HTTPS first. ViewZero asks before opening a site without encryption. Local addresses are exempt.
- Sites can ask for the camera, microphone, location and clipboard. An answer lasts until the window closes. All other permissions are blocked.
- Popups that follow a click open in a tab and keep their link to the page that opened them. Other popups are blocked, and so are popups that the filter lists name.
- ViewZero for Windows looks for a new version on GitHub at launch and on the About page. It installs one only after you agree, and only if the file matches the SHA-256 that GitHub lists. You can turn off the check at launch. The Linux and Mac versions do not update themselves yet.
- A blocked request fails like a lost connection, so a page cannot take our answer as a sign that it got through.
- `assets/extra.txt` adds ViewZero's own rules for advertising and measurement services that the public lists leave out. They apply to other sites only, so the services' own pages still open.
- ViewZero looks for advert boxes again a few times after a page loads, because many arrive late.
- A page that opens a tab cannot send itself to another site right after, which is a common ad trick. Turn off Shields for the site if this stops something you want.
- The web engine does not search the local network for devices, so Windows has no reason to ask about network access. Video calls do not reveal your local address.
- A page that answers a click by opening a copy of itself is stopped, and ViewZero goes to the link you clicked.
- Screenshots are saved as PNG in `Pictures\ViewZero`. Recordings are saved as MP4 in `Videos\ViewZero` with the sound of the pages, but not the microphone. Only the page area is recorded.
- ViewZero shows its own page when a site cannot be opened.
- Private windows start with your saved settings. Changes made in them are not saved.
- Private windows use WebView2 InPrivate and an in-memory app database. Private windows may share the same private session. Closing all private windows ends that session. Saved files and screenshots remain on disk. A timed private window requests closure after 15 minutes and may prompt if a transfer is still active.
- EasyList and EasyPrivacy are compiled into the Windows browser. With updates enabled, normal windows check on web engine startup and hourly for a missing or four-day-old cache. Updates use HTTPS with no cookies, no redirects, bounded sizes and timeouts. An unsuccessful validation keeps the previous filters. Private windows read the local lists without checking for updates. The design runs no background service.
- Cosmetic filtering applies a bounded set of matching CSS selectors after DOM load. Downloaded scriptlets are never executed. Ads served by the same site as the content and dynamic page changes may still appear. This browser does not reproduce all Brave Shields features. Use a maintained production browser for sensitive activity until this prototype has had further testing and review.

## Clear browsing data

- Open it from History, from Privacy, or with Ctrl+Shift+Delete. Choose a time and what to delete. The data is deleted from the PC, not only from the list. Bookmarks and downloaded files stay.
- "Delete data on exit" is off until you tick something and press "Save". It runs when the last normal window closes. If ViewZero or Windows stops before that, the next start does it.
- Browsing history includes the tabs that would open again.

## Extensions

- Extensions are for Windows only. They come from the Chrome Web Store. ViewZero changes the "Add to Chrome" button there to "Add to ViewZero".
- ViewZero checks that each file is signed with the key that belongs to the extension's id, and adds nothing before you agree. An update asks again.
- ViewZero adds a small script to each extension, so that it finds the tab in front. The script is `src/extension.js`.
- An extension that only works when its own toolbar button is pressed, without a window, cannot be started. An extension that asks for access to a page only at that moment does not get it.
- Updates are not automatic. Press "Look for updates".

## Torrents

- A click on a magnet link, or a finished `.torrent` download, opens a question. "Yes" downloads in ViewZero. "No" offers the app that Windows uses for torrents, if there is one. A page cannot raise the question without a click.
- The download runs in `ViewZero-Torrent.exe`, which uses [librqbit](https://github.com/ikatson/rqbit). It starts with the first torrent and ends with the last, so it costs nothing otherwise.
- It only makes outgoing connections and does not upload, so Windows has no reason to ask about network access. Others who share the torrent can see your IP address, as with every torrent app. This is also true in private windows.
- Files go to `Downloads\ViewZero torrents`, where every torrent has a folder of its own. A new torrent never overwrites a file: its folder gets a number if the name is taken. File names that could leave that folder are refused. Finished files carry the Windows mark for files from the internet.
- Torrents have a page of their own under Downloads. Unfinished ones stay there after a restart and wait for "Resume". "Cancel" removes the unfinished files. Private windows remember nothing.
- Linux and macOS do not have this yet.

## Building and checking

Install stable Rust for x86_64-pc-windows-msvc with the Windows SDK and C++ build tools. Use `cargo build --release --locked` for the application and `cargo test --release --locked` for the offline unit suite. The full Windows suite uses `cargo test --release --locked -- --include-ignored --test-threads=1`. It opens a short-lived test window, saves test files under the temporary directory, renders panel previews into target, and checks both live filter URLs. The tests use a separate profile.

For setup, run `packaging\windows.ps1` from PowerShell. The script builds the app, the torrent downloader in `torrent`, the uninstaller and the setup in `setup`, fails if the setup passes 15 MB or the home screen gets slow or heavy, and generates checksums. Setup accepts `--silent`, `--no-desktop`, `--no-menu` and `--skip-webview2`. The uninstaller accepts `--silent` and `--delete-data`. Release binaries themselves are unsigned.

## Other platforms

Linux and macOS have simpler native WebKit interfaces. They share tab titles, reopening tabs, popups, site permissions, HTTPS first, ViewZero's own error pages, the right-click tools, screenshots, recording and bookmarks. They do not include the Windows dashboard, download manager, automatic EasyList updates or the Windows setup.

- Linux saves to `Pictures/ViewZero` and `Videos/ViewZero`. Recordings have no sound and need an H.264 encoder such as `gstreamer1.0-plugins-ugly`.
- macOS saves to `Pictures/ViewZero` and `Movies/ViewZero`. Recording needs macOS 15 and the Screen Recording permission. Tabs are not unloaded automatically.
- Every change is built and tested on Windows, Linux and macOS by `.github/workflows/build.yml`. The Linux and macOS checks also browse, take a screenshot and record.

On Debian, build against GTK 3 and WebKitGTK 4.1 development packages and use `node packaging/deb.mjs` after a release build. On a Mac, run `sh packaging/mac.sh`.

