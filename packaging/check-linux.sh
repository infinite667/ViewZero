#!/bin/sh
# Drives the built browser on a virtual display and keeps pictures of each step in "check".
set -eu
mkdir -p check
export XDG_PICTURES_DIR="$HOME/Pictures" XDG_VIDEOS_DIR="$HOME/Videos"
openbox & sleep 1
target/release/viewzero --new > check/log.txt 2>&1 & app=$!
trap 'cat check/log.txt; kill $app 2>/dev/null || true' EXIT
snap() { import -window root "check/$1.png"; kill -0 $app; }
go() { xdotool key ctrl+l; sleep 0.5; xdotool type --delay 15 "$1"; xdotool key Return; sleep "$2"; }
sleep 4
xdotool search --onlyvisible --name ViewZero windowactivate --sync || true
snap 1-home
go https://example.com 6; snap 2-page
xdotool key ctrl+shift+s; sleep 2; snap 3-screenshot; xdotool key Return; sleep 1
xdotool key ctrl+shift+e; sleep 5; snap 4-recording; xdotool key ctrl+shift+e; sleep 4; snap 5-recorded; xdotool key Return; sleep 1
xdotool mousemove 700 500 click 3; sleep 2; snap 6-menu; xdotool key Escape; sleep 1
go https://nope-viewzero.invalid 5; snap 7-not-found
go http://http.badssl.com 8; snap 8-http
xdotool mousemove 677 530 click 1; sleep 5; snap 11-http-continued
go https://expired.badssl.com 6; snap 9-certificate
xdotool key ctrl+t; sleep 1; go https://example.org 5; xdotool key ctrl+w; sleep 1; xdotool key ctrl+shift+t; sleep 5; snap 10-reopened
find "$HOME/Pictures" "$HOME/Videos" -type f -exec ls -l {} \; -exec cp {} check/ \;
video=$(ls check/*.mp4 | head -1)
ffprobe -v error -show_entries stream=codec_name,width,height,duration,nb_frames -of default=nw=1 "$video"
ls check/ViewZero*.png
