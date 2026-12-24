#!/usr/bin/env bash
# Opens the installed app without a real screen: in labwc, the window manager of Raspberry Pi OS, or in X11 where labwc
# isn't available. Needs: dbus, and either labwc and grim, or xvfb, openbox and imagemagick.
#   PICTURES=folder ./desktop.sh   to keep a picture
[ -n "$INNER" ] || exec env INNER=1 dbus-run-session -- "$0"
T=$(mktemp -d); export HOME="$T/home" XDG_RUNTIME_DIR="$T/run"; mkdir "$HOME" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY XDG_CONFIG_HOME XDG_DATA_HOME; export LIBGL_ALWAYS_SOFTWARE=1
if command -v labwc > /dev/null; then
  kind=labwc; export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
  labwc > "$T/desktop.log" 2>&1 & desktop=$!
  for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/wayland-0" ] && break; sleep .1; done
  export WAYLAND_DISPLAY=wayland-0
  shot() { grim "$1"; }
else
  kind=X11; export DISPLAY=:78
  Xvfb :78 -screen 0 1280x720x24 > "$T/desktop.log" 2>&1 & desktop=$!
  sleep 1; openbox >> "$T/desktop.log" 2>&1 &
  shot() { import -silent -window root "$1"; }
fi
post-timetable > "$T/app.log" 2>&1 & app=$!
sleep 6; shot "$T/installed.png"
failed=0
kill -0 $app || { echo "BAD the app stopped"; failed=1; }
[ -s "$HOME/.local/share/post-timetable-pi/timetable.json" ] || [ -d "$HOME/.local/share/post-timetable-pi" ] || { echo "BAD nothing was saved"; failed=1; }
[ "$(stat -c %s "$T/installed.png")" -gt 20000 ] || { echo "BAD the screen is empty"; failed=1; }
timeout 5 post-timetable || { echo "BAD a second start should only show the first window"; failed=1; }
kill $app $desktop
cat "$T/app.log"; [ $failed = 0 ] && echo "ok  opens in $kind" || tail -20 "$T/desktop.log"
[ -n "$PICTURES" ] && cp "$T/installed.png" "$PICTURES/"
exit $failed
