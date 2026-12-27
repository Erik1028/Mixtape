#!/bin/bash
# Starts the AppImage on a screen that nobody sees, plays made-up music with it and looks whether it is heard, whether the
# desktop's media buttons work, and whether it ends well. Pictures and notes go to target/tried. It is for a computer of
# its own (GitHub's): it needs xvfb, openbox, xdotool, imagemagick, pulseaudio, libasound2-plugins, playerctl and ffmpeg.
set -uo pipefail
app=$(readlink -f "${1:-target/Mixtape-x86_64.AppImage}")
out=$PWD/target/tried
rm -rf "$out"
mkdir -p "$out"
if [ -z "${INSIDE:-}" ]; then
    export INSIDE=1 HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d) APPIMAGE_EXTRACT_AND_RUN=1
    chmod 700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s "-screen 0 1360x860x24" dbus-run-session -- "$0" "$app"
fi

bad=0
say() { echo "$1" | tee -a "$out/notes.txt"; }
is() { if eval "$2" >/dev/null 2>&1; then say "ok   $1"; else say "BAD  $1"; bad=1; fi; }
wait_for() { for _ in $(seq 60); do eval "$1" >/dev/null 2>&1 && return 0; sleep 0.25; done; return 1; }
picture() { import -window root "$out/$1.png"; }

# Twelve songs of a tone each, with covers.
music=$HOME/Music
mkdir -p "$music"
i=0
for album in "Kék óra" "Night Drive" "Őszi szél"; do
    ffmpeg -v error -f lavfi -i "color=hsl($((i * 40)) 0.6 0.5)" -frames:v 1 -y "$HOME/c.png" 2>/dev/null || convert -size 600x600 "gradient:hsl($((i * 40)),60%,60%)-hsl($((i * 40 + 60)),60%,30%)" "$HOME/c.png"
    for n in 1 2 3 4; do
        i=$((i + 1))
        ffmpeg -v error -f lavfi -i "sine=frequency=$((200 + i * 40)):duration=40" -i "$HOME/c.png" -map 0 -map 1 -c:a libmp3lame -b:a 128k -c:v mjpeg -disposition:v attached_pic \
            -metadata title="Song $i – Dal" -metadata artist="The Pretenders of Sound" -metadata album="$album" -metadata track=$n "$music/$i.mp3"
    done
done
ffmpeg -v error -f lavfi -i "sine=frequency=1000:duration=20" -metadata title="An old WMA" -metadata artist="Someone" "$music/old.wma"
ffmpeg -v error -f lavfi -i "sine=frequency=700:duration=20" -metadata title="日本語の歌" -metadata artist="誰か" "$music/j.flac"

openbox >/dev/null 2>&1 &
pulseaudio --exit-idle-time=-1 --daemonize=yes -n -L "module-null-sink sink_name=out" -L module-native-protocol-unix 2>>"$out/notes.txt"
printf 'pcm.!default { type pulse }\nctl.!default { type pulse }\n' > "$HOME/.asoundrc"
pactl set-default-sink out
loud() { timeout 2 parec -d out.monitor --format=s16le --rate=44100 --channels=1 2>/dev/null | ffmpeg -v info -f s16le -ar 44100 -ac 1 -i - -af volumedetect -f null - 2>&1 | sed -n 's/.*max_volume: \(-\?[0-9]*\).*/\1/p'; }

for page in home songs albums words settings1 mini songs@classic home@cyber; do
    "$app" --data-dir "$HOME/pictures" --folder "$music" --render "$out/render-$page.png" 1180 720 1 "$page" || say "BAD  render $page"
done

data=$HOME/data
begun=$(date +%s%N)
"$app" --data-dir "$data" --folder "$music" >"$out/said.txt" 2>&1 &
wait_for 'xdotool search --name Mixtape'
say "     window after $((($(date +%s%N) - begun) / 1000000)) ms"
sleep 4
is "a window" 'xdotool search --name Mixtape'
is "the desktop knows the player" 'playerctl -l | grep -q mixtape'
picture 1-started
window=$(xdotool search --name Mixtape | tail -1)
xdotool windowactivate --sync "$window"
xdotool key ctrl+f; xdotool type "Song 3"; sleep 1; picture 2-search
at() { xdotool mousemove --window "$window" "$1" "$2" click "${@:3}"; }
at 700 200 --repeat 2 --delay 60 1; sleep 2; picture 3-playing
playerctl metadata >>"$out/notes.txt" 2>&1
is "it plays" '[ "$(playerctl status)" = Playing ]'
v=$(loud); say "     loudest: ${v:-nothing} dB"
is "it is heard" '[ "${v:--99}" -gt -40 ]'
playerctl pause; sleep 1
is "the media key pauses it" '[ "$(playerctl status)" = Paused ]'
v=$(loud); is "it is silent" '[ "${v:--99}" -lt -60 ]'
playerctl play; sleep 0.5; is "and lets it go on" '[ "$(playerctl status)" = Playing ]'
# All the songs again, and the second of them: there has to be a next one.
at 207 107 1; sleep 0.5; at 700 247 --repeat 2 --delay 60 1; sleep 1
one=$(playerctl metadata title); playerctl next; sleep 1
is "the media key goes on to the next" '[ "$(playerctl status)" = Playing ] && [ "$(playerctl metadata title)" != "$one" ]'
is "its cover is there" '[ -s "$(playerctl metadata mpris:artUrl | sed s,file://,,)" ]'
"$app" --data-dir "$data" --folder "$music" & second=$!
wait_for "! kill -0 $second"
is "a second one goes away" "! kill -0 $second"
at 124 550 1; sleep 1.5; picture 4-full; xdotool key Escape; sleep 1
at 1032 39 1; sleep 1; picture 5-mini
pid=$(pgrep -f 'bin/mixtape --data-dir' | head -1)
say "     memory: $(awk '/VmRSS/ {print int($2 / 1024)}' "/proc/$pid/status") MB, processor: $(ps -o %cpu= -p "$pid") %"
kill "$pid"; wait_for "! kill -0 $pid"
is "it ends when it is told to" "! kill -0 $pid"
is "what was set is kept" '[ -s "$data/settings.json" ]'

# A drive like an iPod, as the desktop would show it. This time it is started as anybody starts it.
if [ -e /etc/polkit-1/localauthority ] && command -v udisksctl >/dev/null; then
    dd if=/dev/zero of="$HOME/pod.img" bs=1M count=200 status=none
    mkfs.vfat -F 32 -n TESTPOD "$HOME/pod.img" >/dev/null
    chmod 755 "$HOME"
    device=$(udisksctl loop-setup --no-user-interaction -f "$HOME/pod.img" | grep -o '/dev/loop[0-9]*')
    place=$(udisksctl mount --no-user-interaction -b "$device" | sed 's/.* at //; s/\.$//')
    say "     a drive: $device at $place"
    python3 packaging/linux/pretend.py "$place"
    mkdir -p "$HOME/.config/Mixtape-rust"
    "$app" --folder "$music" >>"$out/said.txt" 2>&1 &
    wait_for 'xdotool search --name Mixtape'; sleep 5
    window=$(xdotool search --name Mixtape | tail -1)
    xdotool windowactivate --sync "$window"
    picture 6-ipod
    is "the iPod was found" 'grep -q "$place" /proc/self/mounts'
    # All songs, the button that copies them, and yes. Two of them have to be converted.
    songs() { grep -ao mhit "$place/iPod_Control/iTunes/iTunesDB" | wc -l; }
    at 110 213 1; sleep 1; at 886 109 1; sleep 1; picture 7-question; xdotool key Return
    for _ in $(seq 80); do [ "$(songs)" = 14 ] && break; sleep 0.25; done
    sleep 1; picture 8-copied
    say "     songs on it: $(songs), files: $(find "$place/iPod_Control/Music" -type f | wc -l)"
    is "all songs are on the iPod" '[ "$(songs)" = 14 ] && [ "$(find "$place/iPod_Control/Music" -type f | wc -l)" = 14 ]'
    find "$place" -type f | sed "s,$place,," | sort >"$out/ipod.txt"
    # Its menu: open, copy all, eject.
    at 110 409 3; sleep 1; picture 9-menu; xdotool key Down Down Down Return
    wait_for '! grep -q "$place" /proc/self/mounts'; sleep 1; picture 10-ejected
    is "it is ejected" '! grep -q "$place" /proc/self/mounts'
    is "its files are whole" 'fsck.vfat -n "$HOME/pod.img"'
    pid=$(pgrep -f 'bin/mixtape --folder' | head -1)
    kill "$pid"; wait_for "! kill -0 $pid"
    cat "$HOME/.config/Mixtape-rust/crash.txt" 2>/dev/null >>"$out/notes.txt"
fi

is "nothing crashed" '[ ! -e "$data/crash.txt" ] && [ ! -e "$HOME/pictures/crash.txt" ]'
cat "$data/crash.txt" "$HOME/pictures/crash.txt" 2>/dev/null >>"$out/notes.txt"
cat "$out/said.txt"
exit $bad
