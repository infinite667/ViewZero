#!/bin/sh
# Drives the built app and keeps pictures of each step in "check".
set -eu
mkdir -p check
dist/ViewZero.app/Contents/MacOS/ViewZero --new > check/log.txt 2>&1 & app=$!
trap 'cat check/log.txt; kill $app 2>/dev/null || true' EXIT
snap() { screencapture -x "check/$1.png" || echo "no picture for $1"; kill -0 $app; }
keys() { osascript -e "tell application \"System Events\" to $1" || echo "key press refused: $1"; }
go() { keys 'keystroke "l" using command down'; sleep 1; keys "keystroke \"$1\""; keys 'key code 36'; sleep "$2"; }
sleep 5
keys "set frontmost of (first process whose unix id is $app) to true"
snap 1-home
go https://example.com 7; snap 2-page
keys 'keystroke "s" using {command down, shift down}'; sleep 3; snap 3-screenshot; keys 'key code 36'; sleep 1
go https://nope-viewzero.invalid 6; snap 4-not-found
go http://http.badssl.com 8; snap 5-http
keys 'click button "Continue anyway" of window 1 of (first process whose frontmost is true)'; sleep 5; snap 10-http-continued
go https://expired.badssl.com 7; snap 6-certificate
keys 'keystroke "t" using command down'; sleep 1; go https://example.org 5
keys 'keystroke "w" using command down'; sleep 1; keys 'keystroke "t" using {command down, shift down}'; sleep 5; snap 7-reopened
keys 'keystroke "e" using {command down, shift down}'; sleep 6; snap 8-recording; keys 'keystroke "e" using {command down, shift down}'; sleep 4; snap 9-recorded
find "$HOME/Pictures/ViewZero" "$HOME/Movies/ViewZero" -type f -exec ls -l {} \; -exec cp {} check/ \; || true
