#!/usr/bin/env bash
# Starts Post Timetable and opens it in the browser.
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
URL="http://127.0.0.1:${PORT:-4680}"
show() { command -v xdg-open >/dev/null && xdg-open "$URL" >/dev/null 2>&1; }

if curl -fs -o /dev/null --max-time 2 "$URL/api/state"; then
  echo "Post Timetable is already running at $URL"; show; exit 0
fi
. "$HERE/find-node.sh"
NODE="$(find_node)" || exit 1
( for _ in $(seq 40); do sleep .25; curl -fs -o /dev/null --max-time 1 "$URL/api/state" && { show; break; }; done ) &
exec "$NODE" "$HERE/server.js"
