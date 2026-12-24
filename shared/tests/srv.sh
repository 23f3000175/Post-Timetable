#!/usr/bin/env bash
# Starts and stops the parts of a test: srv.sh app|noapp|net|nonet
# Tests call this to act out a restart (noapp, app) or a lost connection (nonet, net).
cd "$WORK" || exit 1
end() { [ -f "$1.pid" ] && kill "$(cat "$1.pid")" 2>/dev/null; rm -f "$1.pid"; }
answers() { for _ in $(seq 100); do curl -fs -o /dev/null --max-time 1 "$1" && return 0; sleep .1; done; echo "No answer from $1" >&2; cat app.log >&2; return 1; }
P=http://127.0.0.1:9100
case $1 in
  noapp) end app; pkill -9 -f fake/notify-send; sleep .3 ;;
  nonet) end net; sleep .2 ;;
  net) nohup node "$TESTS/platforms.mjs" > platforms.log 2>&1 < /dev/null & echo $! > net.pid; answers $P/net ;;
  app)
    export PATH="$TESTS/fake:$PATH" DISPLAY=:9 FIND_HOME="$WORK/userhome" DATA_DIR="$WORK/data"
    export NET_URL=$P/net GOOGLE_BASE=$P GOOGLE_TOKEN_URL=$P/gtoken GRAPH_BASE=$P X_BASE=$P
    export POLL_MS=50 RETRY_SCALE="${SCALE:-0.01}" TICK_MS="${TICK:-200}"
    nohup bash -c "exec $ENGINE" > app.log 2>&1 < /dev/null & echo $! > app.pid
    answers http://127.0.0.1:4680/api/state ;;
esac
