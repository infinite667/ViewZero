@echo off
setlocal
rem Development launcher for this PC. Use the installed Evergreen runtime when available.
if not exist "%ProgramFiles(x86)%\Microsoft\EdgeWebView\Application" if not exist "%LOCALAPPDATA%\Microsoft\EdgeWebView\Application" (
    for /d %%R in ("%~dp0.tools\webview\Microsoft.WebView2.FixedVersionRuntime.*.x64") do if exist "%%R\msedgewebview2.exe" set "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=%%~fR"
)
start "" "%~dp0dist\ViewZero.exe"
