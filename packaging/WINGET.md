# Publishing ViewZero on winget

Do this after the release is public on GitHub, because winget downloads the setup from there.
In the commands, replace 0.4.3 with the version you are publishing.

## The first time

1. Install Microsoft's tool: `winget install Microsoft.WingetCreate`
2. Write and check the three winget files, from the ViewZero folder:
   `powershell -ExecutionPolicy Bypass -File packaging\winget.ps1 -Version 0.4.3 -License MIT`
   Use the licence that the repository really has. Without `-License`, the files say "Proprietary".
3. Sign in to GitHub: `wingetcreate token --store`
4. Send it: `wingetcreate submit --prtitle "New package: infinite667.ViewZero version 0.4.3" target\winget\0.4.3`
   This opens a pull request on microsoft/winget-pkgs from your GitHub account.
5. A bot asks you to accept Microsoft's contributor agreement. This is needed once.
6. Microsoft installs ViewZero on a test PC and scans it. Answer within 10 days if the label
   "Needs-Author-Feedback" appears, or the pull request is closed.

After it is merged, anyone can run `winget install infinite667.ViewZero`.

## Later versions

Repeat steps 2 and 4 with the new version, and the title "New version: infinite667.ViewZero version 0.4.4".

The setup is not signed. A virus scanner may flag it by mistake. If so, report it at
https://www.microsoft.com/wdsi/filesubmission and mention that in the pull request.
