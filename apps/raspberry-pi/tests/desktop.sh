#!/usr/bin/env bash
# Opens the installed app in labwc, the window manager of Raspberry Pi OS, without a real screen. Needs: labwc, grim, dbus.
#   PICTURES=folder ./desktop.sh   to keep a picture
[ -n "$INNER" ] || exec env INNER=1 dbus-run-session -- "$0"
T=$(mktemp -d); export HOME="$T/home" XDG_RUNTIME_DIR="$T/run"; mkdir "$HOME" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 LIBGL_ALWAYS_SOFTWARE=1; unset DISPLAY WAYLAND_DISPLAY XDG_CONFIG_HOME XDG_DATA_HOME
labwc > "$T/desktop.log" 2>&1 & desktop=$!
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/wayland-0" ] && break; sleep .1; done
export WAYLAND_DISPLAY=wayland-0
post-timetable > "$T/app.log" 2>&1 & app=$!
sleep 6; grim "$T/installed.png"
failed=0
kill -0 $app || { echo "BAD the app stopped"; failed=1; }
[ -s "$HOME/.local/share/post-timetable-pi/timetable.json" ] || [ -d "$HOME/.local/share/post-timetable-pi" ] || { echo "BAD nothing was saved"; failed=1; }
[ "$(stat -c %s "$T/installed.png")" -gt 20000 ] || { echo "BAD the screen is empty"; failed=1; }
timeout 5 post-timetable || { echo "BAD a second start should only show the first window"; failed=1; }
kill $app $desktop
cat "$T/app.log"; [ $failed = 0 ] && echo "ok  opens on the Pi's desktop" || tail -20 "$T/desktop.log"
[ -n "$PICTURES" ] && cp "$T/installed.png" "$PICTURES/"
exit $failed
