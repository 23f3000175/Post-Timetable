# Prints the path of Node.js 20 or newer. Downloads a private copy if there is none.
find_node() {
  local c
  for c in "$(command -v node 2>/dev/null)" "$HERE/runtime/node" "$HOME"/.nvm/versions/node/*/bin/node "$HOME"/miniconda3/bin/node /usr/bin/node /usr/local/bin/node /snap/bin/node; do
    [ -x "$c" ] && "$c" -e 'process.exit(+process.versions.node.split(".")[0] >= 20 ? 0 : 1)' 2>/dev/null && { echo "$c"; return 0; }
  done
  [ "$(uname -m)" = x86_64 ] || { echo "Install Node.js 20 or newer from https://nodejs.org, then run this again." >&2; return 1; }
  echo "Post Timetable needs Node.js. Downloading a private copy (about 50 MB, one time only)..." >&2
  local tmp; tmp="$(mktemp -d)" || return 1
  if ! curl -fL --progress-bar -o "$tmp/node.tgz" https://registry.npmjs.org/node-linux-x64/-/node-linux-x64-22.24.0.tgz; then
    rm -rf "$tmp"; echo "The download failed. Check the internet connection, or install Node.js from https://nodejs.org." >&2; return 1
  fi
  if [ "$(openssl dgst -sha512 -binary "$tmp/node.tgz" | base64 -w0)" != "vZYPlB3Ivt4JXaj4/JyQy3FOgL8BrEwEoNMhjDA5NgzfkuuoYq3alI41jqdAMjOXbTp1Uc4mLtkU4YJFeVkKIw==" ]; then
    rm -rf "$tmp"; echo "The download was damaged. Run this again." >&2; return 1
  fi
  mkdir -p "$HERE/runtime" && tar -xzf "$tmp/node.tgz" -C "$tmp" && mv "$tmp/package/bin/node" "$HERE/runtime/node" && chmod +x "$HERE/runtime/node"
  rm -rf "$tmp"
  echo "$HERE/runtime/node"
}
