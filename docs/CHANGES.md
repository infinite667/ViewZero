# What changed in ViewZero for Windows

ViewZero shows this list after an update. Put the newest version first. Write every line as "- Title: What changed."

## 0.6.0

- Bookmarks bar: Your bookmarks now sit below the address, with their icons. Those that do not fit are behind the "…" at the end. Right-click one to open it in a new tab, move it to the front or remove it. You can hide the bar under Settings, Appearance.
- YouTube downloads: Below each video on YouTube there is now a Download button. Choose MP4 with any quality the video has, or MP3 with up to 320 kbps. In a playlist you can take the video you watch or the whole list. ViewZero gets the free program yt-dlp from GitHub for this, about 26 MB, when you first open YouTube. You can turn the button off under Settings, Privacy. Please only save what you have the right to save.

## 0.5.9

- Faster: ViewZero has about a quarter less work to do when it opens your first page, and it needs less memory while it starts.
- Smaller: The setup file is about 40% smaller, and the app about a third. ViewZero now takes about 8 MB on your disk instead of 10 MB. No feature was taken out.
- Bug fix, find command: Finding words on a page did not work as it should in 0.5.8. It is fixed.
- Clean-up: We replaced a large part that only looked up the endings of site names, such as "co.uk", with a small list, and packed the ad lists better.

## 0.5.8

- Files on your PC: Web pages, PDF files, pictures, text, music and videos from your PC now open in ViewZero. Choose ViewZero under "Open with" in File Explorer, or type the place of the file in the address bar. Before, nothing happened. A kind of file that ViewZero cannot show now gets a clear message.
- Bug fix, downloads: A download from a link that opens its own tab stayed at 100% in the list, and Pause and Cancel did nothing. The list now follows every download to its end, and both buttons work. The same goes when you close the tab while it downloads.
- Bug fix, second downloads window: With such a link, an empty downloads window of Microsoft Edge appeared as well. It is gone.
- Linux rework: Thanks to our collaborators and contributors, we reworked most of ViewZero for Linux and gave it the features of the Windows version.

## 0.5.7

- Bug fix, ads on video sites: Some sites opened an ad in a new tab when you clicked on a video or on the next episode. They borrowed your click inside the player for the page around it. ViewZero now recognises this and stops the ad. The same goes for ads that open when you click on an empty place, or from the player itself.
- YouTube: In countries with ads, YouTube can hold a video back for the time of the ad it had planned. ViewZero now asks for the video without ads when you go from one video to the next.
- Bug fix, white dots: The search box showed two dots and a small line. They were left over from its grey text. The text now stays whole until you type.
- Bug fix, right-click menu: The search box on the start page and the address bar now have the round ViewZero menu, not the white one of Windows. The small text fields in ViewZero's other windows have a dark one.

## 0.5.6

- YouTube without adverts: Adverts before, during and after a video no longer play, and those on the home page, in search and beside a video are gone. ViewZero takes them out before YouTube can show them, so there is nothing to skip. If you turn the Shield off for YouTube, they come back.
- Bug fix, slower start: Since 0.5.3, ViewZero took about three times as long to show its window. It now opens about twice as fast as 0.5.5.

## 0.5.5

- Questions: A question from a page, such as opening another app or using your camera, now appears at the top, right under the address. It used to be in the middle of the window. It also has rounder corners.
- Notices: Short messages, such as the one about a new version, were on a white background and could be cut off. They now have the dark look of ViewZero, with room at the sides.
- Brave Search: You can now choose Brave Search as your search engine in Privacy. Google is still the default.
- Open tabs: The list of open tabs now shows the icon of each site beside its name.

## 0.5.4

- Bug fix, links to other apps: A button that opens another app, such as the Microsoft Store or Claude, did nothing. ViewZero now asks if you want to open the app.

## 0.5.3

- Bug fix, maximizing: The old picture stayed in the corner for a moment, with black around it, when you maximized the window or made it smaller again. The window now changes in one step, and dragging an edge is smoother.
- Bug fix, starting: ViewZero now opens maximized. While a smaller ViewZero window is open, the next window gets the same size as that one.
- Clean-up: Code and a file that nothing used are gone.

## 0.5.2

- Deleted downloads: A file that you deleted or moved is now marked in the downloads list. A click on it no longer opens an empty folder.
- Resizing: You can resize the window from every side and corner, also when a page is open.
- Reopen tabs: The option to bring back your tabs on launch is now in Appearance. It is off by default, and every profile has its own. It now also works after Windows shuts down.

## 0.5.1

- Downloads: A ring around the downloads button fills up while a file downloads. The button opens a small list, and the list of the web engine no longer appears on top of the page.
- Finished downloads: A small file could stay in the list at 0% after it was complete. It now moves to the finished files.
- Settings: The settings are smaller, so you can click beside them to close them.
- Menu buttons: A second click on a button now closes its menu. It used to close and open again.
- Display scaling: ViewZero follows a change of the Windows display scaling at once, also when you move the window to another screen.

## 0.5.0

- Faster ad blocking: Checking an address against the ad lists now takes about half the time. Every request of a page goes through this check.
- Fresh ad lists: The built-in EasyList and EasyPrivacy are from 24 December 2026.
- Donate: The About page has a button to donate to the developers with PayPal. It opens in a new tab, so ViewZero sees nothing of the payment.

## 0.4.9

- Adverts: The boxes that adverts leave behind now disappear as soon as they appear, also the ones a page adds later. About 70 more advertising and tracking services are blocked.
- Harder to recognise: Sites get slightly different pictures and sounds from your PC, different for each site, so they cannot follow you without cookies. You cannot see or hear the difference. The switch is in Shields, "Make this PC hard to recognise".
- Do not sell or share my data: ViewZero now gives sites this signal, called Global Privacy Control.
- Advertising functions: Sites no longer find the functions of the web engine that measure adverts.

## 0.4.8

- Translation: ViewZero can translate a page into your language, with 58 languages. The button is in the address bar. It happens on your PC, so no page text is sent anywhere. Each language is downloaded once.
- Reading mode: The book button in the address bar, or F9, shows only the article. You can choose the text size and a dark, sepia or light page.
- Vertical tabs: Show your tabs as a list at the left side. Turn it on in Appearance, or right-click a tab. Drag the edge of the list to change its width, down to only the icons.
- Settings: Going from one settings page to another no longer flashes.

## 0.4.7

- Fake addresses: A website could open another site in a new tab and replace it with a page of its own, while the address bar still showed the other site. The address bar now shows what is really open.
- Local network: ViewZero asks before a website connects to a program on your PC or to a device on your network, such as your router.
- Windows files: ViewZero no longer loads a library of Windows from its own folder, where another program could put a fake one.
- Pop-ups: A website could open one new tab without a click, because the engine took ViewZero's own ad hiding for a click.
- Extensions: ViewZero refuses an extension with a false version number, which could have made it delete a folder of yours.
- Task Manager: The program is now called "ViewZero" there.

## 0.4.6

- Profiles: Use ViewZero for work, school or several people, each with its own history, bookmarks, Vault, sign-ins, extensions and settings. Everything you have now is in the profile "Default". Create more on the Profiles page.
- Start window: With several profiles, ViewZero asks which one to open. You can also open a guest window there, which keeps nothing.
- Encryption: History, bookmarks, downloads, open tabs and site settings are now encrypted for your Windows account. ViewZero converts your lists once. When you close the last window, the web engine's own history is deleted and its cache is encrypted.
- Saved logins: When a page asks you to sign in and you have a login for it, a small prompt near the Vault offers to fill it in. The Vault also shows the logins of the open site first.
- Sign-in forms: ViewZero sometimes missed a sign-in form after you went from one page to another. It now finds it.

## 0.4.5

- Passwords: ViewZero can save your passwords, encrypted on this PC behind a master password. The key in the address bar fills them in, and the padlock beside the menu opens the Vault.
- Import: Bring bookmarks and history from Brave, Chrome, Edge, Vivaldi, Opera or Firefox. Open it from Bookmarks, History or Privacy.
- Tab groups: Put tabs in named, coloured groups that fold. You can also drag, pin and mute tabs, and see the icon of each site.
- Site menu: Press the left end of the address to see the connection, cookies, certificate and permissions of a site.
- Extension updates: ViewZero looks for new versions at each start and shows a dot on the Extensions button. It asks before it installs one.
- Developer tools: Inspect, the console and F12 open beside the page. Drag the edge to resize them.
- Shields menu: It is smaller now and scrolls.
- Small windows: Menus no longer reach past the window. They scroll instead.
- Questions: ViewZero asks in its own style, and the page or menu behind the question stays open.
- Extension pages: A page that an extension opens on its own, such as after you remove it, opens in a tab.

## 0.4.4

- Suggestions: The address bar shows your history, bookmarks and searches as you type. Turn off online search suggestions in Privacy.
- Extensions: Add Chrome extensions with the "Add to ViewZero" button in the store. The puzzle button beside the address bar opens them.
- Torrents: Open a magnet link or a torrent file and ViewZero downloads it, after asking you first. Torrents have their own page.
- Clear browsing data: Delete history, cookies, cached files and more from the last 15 minutes up to all time, or each time you close ViewZero.
- Open in folder: Finished downloads and torrents have a button that shows the file in its folder.
- Dates: History and other lists show the date and time again.
- What's new: This window opens after an update and lists the changes of every version since the one you had.

## 0.4.3

- Updates: ViewZero looks for new versions and installs one only after you agree.
- Stronger ad blocking: Pop-up adverts and adverts that a page adds later are blocked too.
- Old tabs stay yours: A page that opens a new tab can no longer turn the old one into an advert.
- New menus: The right-click menu has rounded corners, and the main menu shows more at once.
- Top bar: Screenshot, recording and downloads each have a button.

## 0.4.0

- Recording: Record a page to MP4 with Ctrl+Shift+E.
- Safer connections: ViewZero tries HTTPS first and warns you before it opens a site without it.
- Right-click menu: Bookmark a page, show its source or open the developer tools.
- Error pages: ViewZero shows its own pages when a site does not open.
