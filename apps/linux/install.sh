#!/usr/bin/env bash
# Runs Post Timetable in the background whenever you're logged in, and adds it
# to the apps menu. Undo with: ./install.sh --remove
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
UNIT="$HOME/.config/systemd/user/post-timetable.service"
MENU="$HOME/.local/share/applications/post-timetable.desktop"

if [ "$1" = --remove ]; then
  systemctl --user disable --now post-timetable.service 2>/dev/null
  rm -f "$UNIT" "$MENU"; systemctl --user daemon-reload
  echo "Removed. Your posts are still saved in ~/.local/share/post-timetable."; exit 0
fi
case "$HERE" in *['"\%$`']*) echo "Move this folder somewhere without special characters in its name, then run this again."; exit 1;; esac
. "$HERE/find-node.sh"
NODE="$(find_node)" || exit 1
mkdir -p "$(dirname "$UNIT")" "$(dirname "$MENU")"
cat > "$UNIT" <<UNIT_END
[Unit]
Description=Post Timetable

[Service]
ExecStart="$NODE" "$HERE/server.js"
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
UNIT_END
cat > "$MENU" <<MENU_END
[Desktop Entry]
Type=Application
Name=Post Timetable
Comment=Schedule and reschedule social posts
Exec="$HERE/start.sh"
Icon=$HERE/public/icon.svg
Terminal=false
Categories=Network;Office;
MENU_END
systemctl --user daemon-reload && systemctl --user enable post-timetable.service && systemctl --user restart post-timetable.service \
  && echo "Done. Post Timetable now runs in the background. Open it from your apps menu, or at http://127.0.0.1:4680" \
  || { echo "The background service couldn't be started. You can still run ./start.sh by hand."; exit 1; }
