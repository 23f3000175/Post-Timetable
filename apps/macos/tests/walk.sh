#!/usr/bin/env bash
# Walks through the real app on a Mac, against stand-in platforms, and takes pictures of it.
# Needs a build made with: TESTING=1 ./build.sh
#   PICTURES=folder ./walk.sh   to keep pictures of every page
cd "$(dirname "$0")" || exit 1
here=$PWD root=$(cd ../../.. && pwd) app="$PWD/../out/Post Timetable.app" T=$(mktemp -d) failed=0
T=$(cd "$T" && pwd -P); mkdir "$T/pictures"
node "$root/shared/tests/platforms.mjs" > "$T/platforms.log" 2>&1 & platforms=$!
echo '{"facebook":{"label":"Story House","pageId":"1","token":"t"},"instagram":{"label":"@storyhouse","igId":"1","token":"t"},"x":{"label":"@storyhouse","username":"storyhouse","clientId":"c","clientSecret":"s","refreshToken":"r"}}' > "$T/accounts.json"

launch() { # folder, accounts or -, more arguments
  local a=(); [ "$2" != - ] && a=(--env ACCOUNTS="$T/accounts.json")
  touch "$T/app.log" "$T/app.err"
  open -n -a "$app" --env TOUR="$T" --env STAND_INS=http://127.0.0.1:9100 "${a[@]}" --stdout "$T/app.log" --stderr "$T/app.err" --args --data "$1" "${@:3}"
  for _ in $(seq 100); do pgrep -x PostTimetable >/dev/null && break; sleep .1; done; sleep 3
}
quit() { pkill -x PostTimetable; for _ in $(seq 50); do pgrep -x PostTimetable >/dev/null || break; sleep .1; done; }
tell() { printf '%s\n' "$@" > "$T/do.new"; mv "$T/do.new" "$T/do"; for _ in $(seq 200); do [ -e "$T/do" ] || return 0; sleep .1; done; echo "The app didn't answer: $*"; failed=1; rm -f "$T/do"; }
shot() { screencapture -x "$T/pictures/$1.png" 2>/dev/null || tell "picture pictures/$1"; }
check() { if eval "$2"; then echo "ok  $1"; else echo "BAD $1"; failed=1; fi; }
json() { node -e "const d=JSON.parse(require('fs').readFileSync('$1/timetable.json'));console.log($2)"; }
sent() { curl -s http://127.0.0.1:9100/__ | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).log.filter(e=>e.p==='/2/tweets'&&JSON.parse(e.b).text===process.argv[1]).length))" "$1"; }

# First the way a user opens it, without any settings.
open "$app"; sleep 4
if ! pgrep -x PostTimetable >/dev/null; then
  echo "BAD opens from Finder"
  "$app/Contents/MacOS/PostTimetable" 2>&1 | head -60 & sleep 5; quit
  for f in ~/Library/Logs/DiagnosticReports/PostTimetable*; do head -c 9000 "$f"; done
  exit 1
fi
echo "ok  opens from Finder"; quit

source "$here/steps.sh"

quit; kill $platforms
for f in ~/Library/Logs/DiagnosticReports/PostTimetable*; do
  [ -e "$f" ] || continue
  failed=1; echo "BAD crashed: $(basename "$f")"
  tail -n +2 "$f" | node -e "
    let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{const r=JSON.parse(s),t=r.threads.find(t=>t.triggered)
    console.log(JSON.stringify(r.exception),JSON.stringify(r.asi||{}));for(const f of t.frames.slice(0,30))console.log('   ',r.usedImages[f.imageIndex]?.name,f.symbol||f.imageOffset)})"
done
echo "--- app log"; cat "$T/app.log" "$T/app.err" | tail -40
[ -n "${PICTURES:-}" ] && mkdir -p "$PICTURES" && cp "$T"/pictures/*.png "$PICTURES/"
[ -n "${PRINT:-}" ] && for f in "$T"/pictures/*.png; do
  sips -s format jpeg -s formatOptions 60 "$f" --out "${f%.png}.jpg" >/dev/null 2>&1
  echo "PICTURE $(basename "${f%.png}") $(base64 < "${f%.png}.jpg" | tr -d '\n')"
done
exit $failed
