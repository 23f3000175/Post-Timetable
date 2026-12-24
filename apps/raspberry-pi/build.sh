#!/usr/bin/env bash
# Builds the app and packs it as a .deb in the "out" folder, for the kind of computer it runs on.
# Build on the oldest system that it should run on: a package made on Debian 12 also works on Debian 13.
# Needs: Rust 1.88 or newer, and: sudo apt install build-essential libgtk-4-dev dpkg-dev librsvg2-bin python3
set -euo pipefail
cd "$(dirname "$0")"
id=io.github.post_timetable.PostTimetable
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
cargo build --release --locked -p post-timetable

root=$(mktemp -d); trap 'rm -rf "$root"' EXIT; chmod 755 "$root"
put() { install -Dm"${3:-644}" "$1" "$root/$2"; }
doc=usr/share/doc/post-timetable
put target/release/post-timetable usr/bin/post-timetable 755
put "package/$id.desktop" "usr/share/applications/$id.desktop"
put ../../shared/assets/icon.svg "usr/share/icons/hicolor/scalable/apps/$id.svg"
for s in 48 128 256; do
  rsvg-convert -w $s -h $s ../../shared/assets/icon.svg -o "$root/icon.png"
  put "$root/icon.png" "usr/share/icons/hicolor/${s}x$s/apps/$id.png"
done
rm "$root/icon.png"
for f in Medium SemiBold Bold; do put "../../shared/assets/fonts/Barlow-$f.ttf" "usr/share/fonts/truetype/post-timetable/Barlow-$f.ttf"; done
{
  printf 'Post Timetable\nCopyright 2026 Sachin Kumar\nSource code: https://github.com/23f3000175/Post-Timetable\n\n'
  printf 'This program is free software under the GNU General Public License, version 3, in the file LICENSE next to this one.\n'
  printf 'The Barlow font is under the SIL Open Font License, in OFL.txt. The Rust libraries keep their own licenses, in libraries.txt.gz.\n'
} > "$root/copyright"
put "$root/copyright" $doc/copyright; rm "$root/copyright"
put ../../LICENSE $doc/LICENSE
put ../../shared/assets/fonts/OFL.txt $doc/OFL.txt
cargo metadata --format-version 1 --locked --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" | python3 package/licenses.py | gzip -9n > "$root/$doc/libraries.txt.gz"
chmod 644 "$root/$doc/libraries.txt.gz"

# Which system libraries it needs.
mkdir -p target/deb/debian; : > target/deb/debian/control
needs=$(cd target/deb && dpkg-shlibdeps -O "$root/usr/bin/post-timetable" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: post-timetable
Version: $version
Architecture: $arch
Maintainer: Sachin Kumar <23f3000175@users.noreply.github.com>
Installed-Size: $(du -sk "$root" | cut -f1)
Depends: $needs, ca-certificates
Recommends: ffmpeg, xdg-utils
Section: net
Priority: optional
Homepage: https://github.com/23f3000175/Post-Timetable
Description: Schedule posts to YouTube, Instagram, X and Facebook
 Plan posts by month, week, day or hour, and publish them from your own
 Raspberry Pi: automatically, through the platform's own scheduler, or by
 hand after a reminder. There is no server and no subscription.
END
mkdir -p out
dpkg-deb --root-owner-group --build "$root" "out/PostTimetable-RaspberryPi-$arch.deb"
