#!/usr/bin/env bash
# Walks through the real app on a screen of its own, against stand-in platforms, and takes pictures of it.
# Needs: node, xvfb, openbox, xdotool, imagemagick, ffmpeg, dbus, and a build made with
#   cargo build --features testing
#   PICTURES=folder ./walk.sh [steps.sh]   to keep the pictures
[ -n "$DBUS_SESSION_BUS_ADDRESS$INNER" ] && [ -n "$INNER" ] || exec env INNER=1 dbus-run-session -- "$0" "$@" 2> >(grep -v dbus-daemon >&2)
cd "$(dirname "$0")" || exit 1
here=$PWD root=$(cd ../../.. && pwd) T=$(mktemp -d) failed=0
app=${APP:-$PWD/../target/debug/post-timetable}
mkdir "$T/pictures"
export HOME="$T/home" XDG_RUNTIME_DIR="$T/run" XDG_CONFIG_HOME="$T/home/.config" XDG_DATA_HOME="$T/home/.local/share" GSK_RENDERER=cairo NO_AT_BRIDGE=1 GDK_BACKEND=x11 GTK_USE_PORTAL=0
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$XDG_DATA_HOME"; chmod 700 "$XDG_RUNTIME_DIR"; [ -d /root/.fonts ] && ln -s /root/.fonts "$HOME/.fonts"
export DISPLAY=:${SCREEN:-77}
Xvfb "$DISPLAY" -screen 0 1440x900x24 >/dev/null 2>&1 & screen=$!
sleep 1; openbox >/dev/null 2>&1 & wm=$!
node "$root/shared/tests/platforms.mjs" > "$T/platforms.log" 2>&1 & platforms=$!
trap 'kill $pid $platforms $wm $screen 2>/dev/null' EXIT
echo '{"facebook":{"label":"Story House","pageId":"1","token":"t"},"instagram":{"label":"@storyhouse","igId":"1","token":"t"},"x":{"label":"@storyhouse","username":"storyhouse","clientId":"c","clientSecret":"s","refreshToken":"r"}}' > "$T/accounts.json"
sleep 1

launch() { # folder, accounts or -, more arguments
  local a=(); [ "$2" != - ] && a=(ACCOUNTS="$T/accounts.json")
  env TOUR="$T" STAND_INS=http://127.0.0.1:9100 "${a[@]}" "$app" --data "$1" "${@:3}" >> "$T/app.log" 2>&1 & pid=$!
  sleep "${WAIT:-2.5}"
}
quit() { kill "$pid"; wait "$pid" 2>/dev/null; }
tell() {
  printf '%s\n' "$@" > "$T/do.new"; mv "$T/do.new" "$T/do"
  for _ in $(seq 200); do [ -e "$T/do" ] || return 0; kill -0 "$pid" 2>/dev/null || break; sleep .1; done
  echo "BAD the app didn't answer: $*"; failed=1; rm -f "$T/do"
}
said() { grep '^editor' "$T/app.log" | tail -1; }
window() { xdotool search --onlyvisible --name 'Post Timetable' | tail -1; }
size() { xdotool windowmove "$(window)" 0 0 windowsize "$(window)" "$1" "$2"; sleep 1; }
shot() { import -silent -window "${2:-root}" "$T/pictures/$1.png"; }
check() { if eval "$2"; then echo "ok  $1"; else echo "BAD $1"; failed=1; fi; }
json() { node -e "const d=JSON.parse(require('fs').readFileSync('$1/timetable.json'));console.log($2)"; }
sent() { curl -s http://127.0.0.1:9100/__ | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).log.filter(e=>e.p==='/2/tweets'&&JSON.parse(e.b).text===process.argv[1]).length))" "$1"; }

source "${1:-$here/steps.sh}"

echo "--- app log"; grep -v '^editor' "$T/app.log" | sort | uniq -c | head -40
[ -n "${PICTURES:-}" ] && mkdir -p "$PICTURES" && cp "$T"/pictures/*.png "$PICTURES/"
exit $failed
