#!/usr/bin/env bash
# Linux : paquet .deb (Debian, Ubuntu, Mint…) et archive .tar.gz (autres distributions).
#   tools/package/linux.sh <programme> <dossier de sortie>
set -euo pipefail
exe=$(realpath "$1"); mkdir -p "$2"; out=$(realpath "$2")
cd "$(dirname "$0")/../.."
v=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
arch=$(dpkg --print-architecture)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
chmod 755 "$d"

root="$d/usr"
install -Dm755 "$exe" "$root/bin/lynxi"
install -Dm644 tools/package/lynxi.desktop "$root/share/applications/lynxi.desktop"
for s in 16 24 32 48 64 128 256; do install -Dm644 "assets/icon-$s.png" "$root/share/icons/hicolor/${s}x${s}/apps/lynxi.png"; done
install -Dm644 LICENSE "$root/share/doc/lynxi/copyright"
install -Dm644 NOTICE "$root/share/doc/lynxi/NOTICE"

# Archive : le même contenu, avec un petit script d'installation pour l'utilisateur seul (sans mot de passe).
t="$d/lynxi-$v"; mkdir "$t"; cp -r "$root/bin" "$root/share" "$t/"
cat > "$t/install.sh" <<'I'
#!/bin/sh
# Installe Lynxi dans ~/.local (sans droits d'administrateur). Il faut WebKitGTK 4.1 (2.40 ou plus récent).
set -e
cd "$(dirname "$0")"
if ldd bin/lynxi | grep -q 'not found'; then
  echo "Il manque des bibliothèques :"; ldd bin/lynxi | grep 'not found'
  echo "Fedora : sudo dnf install webkit2gtk4.1    Arch : sudo pacman -S webkit2gtk-4.1    openSUSE : sudo zypper install libwebkit2gtk-4_1-0"
  exit 1
fi
mkdir -p ~/.local/bin ~/.local/share
cp bin/lynxi ~/.local/bin/
cp -r share/applications share/icons ~/.local/share/
sed -i "s|^Exec=lynxi|Exec=$HOME/.local/bin/lynxi|" ~/.local/share/applications/lynxi.desktop
command -v update-desktop-database >/dev/null && update-desktop-database ~/.local/share/applications || true
echo "Lynxi est installé : il est dans le menu des applications."
I
chmod 755 "$t/install.sh"
tar -C "$d" --owner=0 --group=0 -czf "$out/Lynxi-linux-$arch.tar.gz" "lynxi-$v"
rm -rf "$t"

mkdir "$d/DEBIAN"
cat > "$d/DEBIAN/control" <<C
Package: lynxi
Version: $v
Architecture: $arch
Maintainer: Spkyspp <spkyspp@users.noreply.github.com>
Section: web
Priority: optional
Homepage: https://github.com/Spkyspp/lynxi
Installed-Size: $(du -sk "$root" | cut -f1)
Depends: libc6 (>= 2.35), libwebkit2gtk-4.1-0 (>= 2.40), libgtk-3-0 | libgtk-3-0t64, xdg-utils
Recommends: gstreamer1.0-plugins-good, gstreamer1.0-libav, tor, ffmpeg, gnome-keyring | kwalletmanager
Provides: www-browser, x-www-browser
Description: Light and private web browser
 Lynxi blocks ads and trackers, keeps passwords encrypted and stays light.
 It is written in Rust and uses the WebKitGTK engine of the system.
C
dpkg-deb --root-owner-group -Zxz --build "$d" "$out/Lynxi-linux-$arch.deb"
ls -lh "$out"
