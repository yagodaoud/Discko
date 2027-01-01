#!/bin/bash
# End to end on Linux, on a D-Bus just for the test: ./tests/linux.sh PATH_TO_LISTEN
[ -n "$INSIDE" ] || { INSIDE=1 exec dbus-run-session -- bash "$0" "$@"; }
here=$(cd "$(dirname "$0")" && pwd); data=$(mktemp -d); mkdir -p "$data/applications"
trap 'rm -rf "$data"' EXIT
# an installed "spotify" that is really the test player
printf '[Desktop Entry]\nName=Spotify\nExec=python3 "%s/player.py" spotify stopped 9 %%U\n' "$here" > "$data/applications/spotify.desktop"
export XDG_DATA_HOME=$data XDG_DATA_DIRS=$data
sed 's/#.*//' <<'END' | "$1" &
wait 1
apps                # a browser loses to the music app
state
volume 20 45
next
wait 2
seek 40
wait 0.5
state
play
wait 1
state
play
shuffle on
repeat one
wait 2.5
state              # what was left after the promise expired
front
address spotify:track:zzz
wait 5
state              # closed: still on show, stopped
volume 3
next
play               # opens again and plays
wait 6
state
wait 8
address spotify:album:abc
wait 4
state
quit
END
python3 "$here/player.py" firefox.instance_1_2 playing 5 &
python3 "$here/player.py" spotify playing 11 &
wait %1
echo "saved:"; cat "$data/discko/ultima.txt"
