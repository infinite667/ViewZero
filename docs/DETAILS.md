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
| Print, or find in the page | Ctrl+P, Ctrl+F |
| Next or previous match | F3 or Enter, Shift+F3 or Shift+Enter |
| Zoom in, out, reset | Ctrl+plus, Ctrl+minus, Ctrl+0 |
| Settings | Ctrl+comma |
| Clear active profile data | Ctrl+Shift+Delete |

Open the shield beside the address bar to see blocked requests grouped by hostname and resource type. Click On to pause filtering for that hostname across this window and reload. Click Off to resume. Select Shields in Settings to see the list versions or update them. The filter list status and per-page count describe ViewZero's filtering. WebView2 may block additional resources independently.

Type while the History, Bookmarks or Downloads panel is open to filter entries. Press Backspace to revise the query and Escape to close the panel. The × next to an entry removes the record only. "Open in folder" shows a finished file in its folder. The Downloads folder button opens the Windows Downloads folder. Files saved elsewhere remain at their chosen paths.

## Performance and privacy

- The home screen uses the built-in mountain image or a solid background. Typing starts the web engine locally by default. You can disable this in Performance. A plain domain uses HTTPS. Explicit HTTP is supported with a warning.
- The memory indicator samples private committed memory in the app and accessible WebView2 processes. Shared engine processes may include other windows. Inactive tabs request suspension. Unloading background tabs releases their views and loses unsaved page state.
- Tab restore is optional. It saves up to 60 distinct addresses from the last normal window closed. Only the first is loaded immediately. Clearing profile data turns off restore and clears the saved list. Browser data lives under `%LOCALAPPDATA%\ViewZero`. See "Encryption on this PC" below for what is encrypted there.
- Tabs unused for 30 minutes unload, unless they play audio or hold typed text in the main page. Text typed inside an embedded frame is not detected.
- HTTP addresses are tried over HTTPS first. ViewZero asks before opening a site without encryption. Local addresses are exempt.
- Sites can ask for the camera, microphone, location and clipboard. An answer lasts until the window closes, unless you choose Allow or Block for the site in the site menu. Kinds of access that the site menu does not list are blocked.
- Popups that follow a click open in a tab and keep their link to the page that opened them. Other popups are blocked, and so are popups that the filter lists name.
- ViewZero for Windows and Linux looks for a new version on GitHub at launch and on the About page. It installs one only after you agree, and only if the file matches the SHA-256 that GitHub lists. You can turn off the check at launch. The Mac version does not update itself yet.
- A blocked request fails like a lost connection, so a page cannot take our answer as a sign that it got through.
- `assets/extra.txt` adds ViewZero's own rules for advertising and measurement services that the public lists leave out. They apply to other sites only, so the services' own pages still open.
- On YouTube, the list of adverts comes in the same answer as the video. `src/start.js` takes that list out before the player reads it, so no advert starts. It also takes adverts out of Shorts, the home page, search and the list beside a video. YouTube changes often, so this part may need updates. When you go from one video to the next, the page also asks for the video without adverts, because the server can hold back a video that had adverts planned. The first video of a freshly opened page comes inside the page itself, so nothing can be asked there.
- A new tab for another site only opens after a real click on the page: on a link, a button or something else that can be clicked. A frame from another site may open its own site, the site around it, sign-in windows, and a link that you click. `src/clicks.js` notes the clicks, in a world that the page cannot reach. If you allow pop-ups for a site, this rule is off there.
- ViewZero hides advert boxes as soon as a page adds them, also long after it has loaded.
- "Make this PC hard to recognise" in Shields changes what pages read back from pictures and sounds they make, by less than anyone can see or hear. The change is different for each site and each start, so sites cannot use it to follow you. Large pictures stay exact, so photo editors work as before. Code that a page runs in the background, called a worker, still gets the exact values.
- Sites get the Global Privacy Control signal, which asks them not to sell or share your data. ViewZero also takes away the functions of the web engine that measure and choose adverts.
- Turning Shields off for a site turns all of this off for it too.
- A page that opens a tab cannot send itself to another site right after, which is a common ad trick. Turn off Shields for the site if this stops something you want.
- The web engine does not search the local network for devices, so Windows has no reason to ask about network access. Video calls do not reveal your local address.
- A page that answers a click by opening a copy of itself is stopped, and ViewZero goes to the link you clicked.
- Screenshots are saved as PNG in `Pictures\ViewZero`. Recordings are saved as MP4 in `Videos\ViewZero` with the sound of the pages, but not the microphone. Only the page area is recorded.
- ViewZero shows its own page when a site cannot be opened.
- Private windows start with your saved settings. Changes made in them are not saved.
- Private windows use WebView2 InPrivate and an in-memory app database. Private windows may share the same private session. Closing all private windows ends that session. Saved files and screenshots remain on disk. A timed private window requests closure after 15 minutes and may prompt if a transfer is still active.
- EasyList and EasyPrivacy come with the Windows browser as compressed text. With updates enabled, normal windows check on web engine startup and hourly for a missing or four-day-old cache. Updates use HTTPS with no cookies, no redirects, bounded sizes and timeouts. An unsuccessful validation keeps the previous filters. Private windows read the local lists without checking for updates. The design runs no background service.
- Cosmetic filtering applies matching CSS selectors in the main page from its start. Downloaded scriptlets are never executed. Ads served by the same site as the content may still appear. This browser does not reproduce all Brave Shields features. Use a maintained production browser for sensitive activity until this prototype has had further testing and review.

## Profiles

- Windows only. The first profile is "Default" and uses the folder `%LOCALAPPDATA%\ViewZero`, as earlier versions did. The others are in its subfolder `Profiles`. Names and colors are in `profiles.json`. Nothing about profiles leaves the PC.
- Each profile has its own history, bookmarks, Vault with its own master password, cookies, extensions, torrents list and settings. A new one starts empty. The block lists are shared, because they are the same for everyone.
- With several profiles, ViewZero asks at the start which one to open. "Ask at the start" on the Profiles page turns that off. A link from another program opens in a window that is already open, or in the profile that you used last.
- The button beside the address bar shows the profile of the window. It appears when there are several.
- Deleting a profile deletes its folder from the PC. "Default" can be renamed, but not deleted.
- Profiles keep things apart. They are not a lock: whoever uses your Windows account can open each of them, except for their Vaults.
- A guest window uses no profile. It has no Vault and no extensions, and its folder is emptied after it closes.

## Encryption on this PC

- History, bookmarks, download records, open tabs, group names and the sites with settings are encrypted in `browser.db` with AES-256-GCM. Each profile has a random key, which Windows protects for your account. A copy of the file, another account on the PC, or a disk in another PC does not give the addresses away.
- The first start of 0.4.6 encrypts what earlier versions saved. It compares every entry before it replaces the old data, and changes nothing if one differs.
- A program that runs in your Windows account can ask Windows for the same key. Only the Vault needs a password that Windows does not have.
- After a new installation of Windows, a copy of the folder no longer opens. ViewZero then says so and offers to start with empty lists.
- The web engine keeps a history of its own without encryption. ViewZero turns it off and deletes what is there when the last window closes. Links that you visited therefore do not change color.
- When the last window of a profile closes, the engine's lists of sites are deleted and its cache becomes one encrypted file, `cache.sealed`, with the same key. The next start opens it in the background, so pages still load from the cache. It holds up to 128 MB. While ViewZero is open, and after a crash until ViewZero has been opened and closed again, the cache is readable on the disk.
- The names of sites that set cookies, and the data that sites store, stay on the disk in a form that others can read, because sign-ins need them. The contents of cookies are encrypted. "Clear browsing data" with "Delete data on exit" removes them, and signs you out.

## Clear browsing data

- Open it from History, from Privacy, or with Ctrl+Shift+Delete. Choose a time and what to delete. The data is deleted from the PC, not only from the list. Bookmarks and downloaded files stay.
- "Delete data on exit" is off until you tick something and press "Save". It runs when the last normal window closes. If ViewZero or Windows stops before that, the next start does it.
- Browsing history includes the tabs that would open again.

## Extensions

- Extensions are for Windows only. They come from the Chrome Web Store. ViewZero changes the "Add to Chrome" button there to "Add to ViewZero".
- ViewZero checks that each file is signed with the key that belongs to the extension's id, and adds nothing before you agree. An update asks again.
- ViewZero adds a small script to each extension, so that it finds the tab in front. The script is `src/extension.js`.
- An extension that only works when its own toolbar button is pressed, without a window, cannot be started. An extension that asks for access to a page only at that moment does not get it.
- At each start ViewZero asks the Chrome Web Store whether newer versions exist, which tells the store the ids and versions of your extensions. A dot on the Extensions button shows that there are some. Nothing is downloaded before you press "Update". You can turn the check off on the About page.
- With several updates, "Update all" installs those that ask for no new access. An update that wants more access shows what is new and always needs its own answer. "Skip" leaves one for later.

## Passwords

- Windows only. The file is `passwords.vault` in the folder of the profile. ViewZero itself cannot open it without the master password.
- A random 256-bit key encrypts the list with AES-256-GCM, through the cryptography of Windows. That key is itself encrypted with a key made from the master password by Argon2id, with 256 MB of memory and three passes. A random secret that Windows protects for your account is part of the input, so a copy of the file is useless on its own. The length of the file is rounded up, so it says little about how many passwords there are.
- Post-quantum methods such as ML-KEM protect keys that two computers exchange. Nothing is exchanged here. Symmetric encryption with 256-bit keys is what NIST uses as its highest reference level against quantum computers.
- The padlock button beside the menu opens the Vault. It shows an open padlock while the passwords are unlocked.
- It locks after 10 minutes without use of the PC, when Windows locks and when ViewZero closes. "Stay unlocked" turns the first two off. While it is unlocked, a program that controls your Windows account could read the passwords from memory. No password manager can prevent that.
- ViewZero offers and fills passwords only on HTTPS pages and on localhost, only in the main page and not in frames, and only on the exact site they were saved for. "www." makes no difference. It never fills anything before you press "Fill in".
- The script that finds sign-in forms is `src/login.js`. It runs in a world of its own that the page cannot see. It is not loaded when "Offer to save passwords" is off and nothing is saved.
- When a page asks for a sign-in and a login is saved for that site, a small prompt opens near the Vault button. If the Vault is locked, it asks for the master password first. To know that, ViewZero keeps the addresses of the sites in the Vault, without names or passwords, in the encrypted list of the profile. After you close the prompt it stays away in that tab until you leave the site. "Suggest saved logins" in the Vault turns it off.
- After a sign-in with another password than the saved one, ViewZero asks: "Update", "Keep both" or "Not now". A login with another name is saved beside the first. A refused sign-in asks nothing.
- A copied password stays out of the clipboard history and leaves the clipboard after 30 seconds.
- "Import" reads the CSV file that other browsers export. That file is not encrypted, so delete it afterwards. "Back up" writes an encrypted file that opens on any PC with the master password.
- Clearing browsing data keeps saved passwords.

## Importing

- ViewZero reads bookmarks and history from Brave, Chrome, Edge, Vivaldi, Chromium, Opera, Opera GX and Firefox, from every profile. It works on a temporary copy and changes nothing in the other browser.
- It takes the newest 3,000 pages of history. Bookmark folders become one list.

## Tabs

- Drag a tab to move it, or onto a group to add it. Right-click it to pin, mute, duplicate or group it. A click on the name of a group folds it, and a right-click changes its name and colour.
- Groups and pinned tabs come back with "Reopen tabs on launch", in Appearance. Every profile has its own switch.

With "Vertical tabs" in Appearance the tabs are a list at the left side, and the window has one row at the top instead of two. The edge of the list can be dragged. Below 130 pixels it shows only the icons.

## Reading mode

The book button shows on pages that look like an article, and F9 tries it on any page. Mozilla's Readability finds the article in a copy of the page. ViewZero removes scripts, forms, frames and styles from it and shows it in a layer above the page. The scripts run in a world of their own, so the page cannot call or change them. The page itself stays as it was.

## Translation

The engine is Mozilla's Bergamot, the one in Firefox. It runs as WebAssembly in a page of its own that has no window, no extensions and no network: ViewZero answers all its requests itself. The page closes 90 seconds after the last use, which frees about 260 MB.

- The first use of a language downloads the engine (1.2 MB) and one or two directions of about 15 to 60 MB each from `firefox.settings.services.mozilla.com` and `firefox-settings-attachments.cdn.mozilla.net`. Every file must match its SHA-256. The one of the engine is fixed in ViewZero.
- The files are in `%LOCALAPPDATA%\ViewZero\Languages` for all profiles. The Translation page removes them.
- Languages other than English go through English.
- What you see is translated first. Text that the page adds later follows. Further pages of the same site in the same language follow until you press "Show original".
- ViewZero puts text back only as text, never as code of the page. Text inside frames is not translated.
- The language comes from the page, but common words overrule it when they are clear. This happens on your PC.

## Developer tools

- F12, "Inspect" and "Open console" open them at the right side of the page. Each tab has its own. Drag the edge to change the width. The two buttons above them open a window of their own or close them.
- The tools are Microsoft's, from WebView2, which only offers them as a separate window. ViewZero attaches that window to its own. Turn this off in Appearance with "Developer tools at the side".
- ViewZero turns off their welcome page and the buttons that send parts of the page to Microsoft Copilot.

## Site menu

- It shows how the page is encrypted, its certificate, its cookies and stored data, and 18 permissions that you can allow or block for the site.
- It lists only what the web engine lets ViewZero enforce. USB, serial, virtual reality and similar access stay blocked everywhere.

## Links to other apps

- A link that opens another app, such as the Microsoft Store, brings up a question with the name of the app and the site that asks. Nothing opens without a yes, and ViewZero does not remember the answer.
- Only the page in front can ask. If you refuse a question that came up without a click, that site needs a click to ask again.
- Some kinds of links never reach another app, for example `file:`, `search-ms:` and `ms-msdt:`, because attacks on Windows have used them.

## Torrents

- A click on a magnet link, or a finished `.torrent` download, opens a question. "Yes" downloads in ViewZero. "No" offers the app that Windows uses for torrents, if there is one. A page cannot raise the question without a click.
- The download runs in `ViewZero-Torrent.exe`, which uses [librqbit](https://github.com/ikatson/rqbit). It starts with the first torrent and ends with the last, so it costs nothing otherwise.
- It only makes outgoing connections and does not upload, so Windows has no reason to ask about network access. Others who share the torrent can see your IP address, as with every torrent app. This is also true in private windows.
- Files go to `Downloads\ViewZero torrents`, where every torrent has a folder of its own. A new torrent never overwrites a file: its folder gets a number if the name is taken. File names that could leave that folder are refused. Finished files carry the Windows mark for files from the internet.
- Torrents have a page of their own under Downloads. Unfinished ones stay there after a restart and wait for "Resume". "Cancel" removes the unfinished files. Private windows remember nothing.
- Linux has the same downloader as `viewzero-torrent`. macOS does not have it yet.

## Building and checking

Install stable Rust for x86_64-pc-windows-msvc with the Windows SDK and C++ build tools. Use `cargo build --release --locked` for the application and `cargo test --release --locked` for the offline unit suite. The full Windows suite uses `cargo test --release --locked -- --include-ignored --test-threads=1`. It opens a short-lived test window, saves test files under the temporary directory, renders panel previews into target, and checks both live filter URLs. The tests use a separate profile.

For setup, run `packaging\windows.ps1` from PowerShell. The script builds the app, the torrent downloader in `torrent`, the uninstaller and the setup in `setup`, fails if the setup passes 15 MB or the home screen gets slow or heavy, and generates checksums. Setup accepts `--silent`, `--no-desktop`, `--no-menu` and `--skip-webview2`. The uninstaller accepts `--silent` and `--delete-data`. Release binaries themselves are unsigned.

## Other platforms

Linux uses GTK 3 and WebKitGTK, and has the features of the Windows version. The files are `src/linux_*.rs`. Where the web engine has no way to do something, ViewZero does it another way or leaves it out: some extensions do not work, cookies can only be deleted all at once, and downloads cannot be paused.

macOS has a simpler native WebKit interface, with tab titles, reopening tabs, popups, site permissions, HTTPS first, error pages, the right-click tools, screenshots, recording and bookmarks.

- Linux saves to `Pictures/ViewZero` and `Videos/ViewZero`. Recordings have no sound and need an H.264 encoder such as `gstreamer1.0-plugins-ugly`.
- macOS saves to `Pictures/ViewZero` and `Movies/ViewZero`. Recording needs macOS 15 and the Screen Recording permission. Tabs are not unloaded automatically.
- Every change is built and tested on Windows, Linux and macOS by `.github/workflows/build.yml`. The Linux and macOS checks also browse, take a screenshot and record.

On Debian, build against GTK 3 and WebKitGTK 4.1 development packages and use `node packaging/deb.mjs` after a release build. On a Mac, run `sh packaging/mac.sh`.

