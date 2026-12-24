#!/usr/bin/env bash
# Runs the behavior tests against one engine.
#   run.sh "node /path/to/apps/linux/server.js"
#   run.sh /path/to/TestHost
export TESTS="$(cd "$(dirname "$0")" && pwd)" ENGINE="${1:?Give the command that starts the engine}"
export WORK="$(mktemp -d)"; WORK="$(cd "$WORK" && pwd -P)"
cd "$WORK" || exit 1
srv() { bash "$TESTS/srv.sh" "$1"; }
trap 'srv noapp; srv nonet; rm -rf "$WORK"' EXIT
api() { curl -s -o /dev/null -H "Origin: http://127.0.0.1:4680" -X POST "http://127.0.0.1:4680/api/$1" -d "$2"; }

# Files to post. The engines never look inside them.
head -c 40000000 /dev/urandom > big.mp4
head -c 130000 /dev/urandom > v.webm
head -c 55000 /dev/urandom > p.jpg
passed=0; broken=0
suite() { # name, seconds allowed
  echo "== $1"
  node "$TESTS/$1.mjs" > out.txt 2>&1 & local pid=$! n=0
  while kill -0 $pid 2>/dev/null; do sleep 1; n=$((n + 1)); [ $n -gt "$2" ] && { kill $pid; echo "Took too long" >> out.txt; break; }; done
  wait $pid; local code=$?
  cat out.txt; passed=$((passed + $(grep -c '^ok' out.txt)))
  [ $code -eq 0 ] || { broken=1; echo "FAILED. The engine said:"; tail -20 app.log; }
}
fresh() { srv noapp; srv nonet; rm -rf data userhome *.log; srv net; srv app; }
connected() { fresh; api connect/meta '{"appId":"a","appSecret":"SEKRET","token":"t"}'; api meta/page '{"pageId":"pg1"}'; srv noapp; node "$TESTS/accounts.mjs" || broken=1; srv app; }

export ALERTS=off SCALE=0.003 TICK=300
fresh; suite first-post 60; srv noapp; node "$TESTS/accounts.mjs" || broken=1
srv app; suite posting 90; srv noapp; sleep 3; node "$TESTS/leftovers.mjs"; srv app; sleep 1.5; suite after-restart 10
unset ALERTS SCALE TICK
connected; suite schedulers 150
connected; suite offline 130
connected; suite cleanup 90
connected; mkdir -p userhome/{Videos,Downloads,.hidden,Projects/game}; suite originals 120

echo "$passed checks passed."
exit $broken
