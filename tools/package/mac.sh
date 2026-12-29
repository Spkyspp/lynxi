#!/usr/bin/env bash
# Mac : Lynxi.app (puces Apple et Intel) dans une image disque.
#   tools/package/mac.sh <dossier de sortie> <programme> [<programme pour l'autre puce>]
# Tor est pris sur torproject.org, comme pour l'installateur Windows, et son empreinte est vérifiée.
set -euo pipefail
mkdir -p "$1"; out=$(cd "$1" && pwd); shift
exes=(); for e in "$@"; do exes+=("$(cd "$(dirname "$e")" && pwd)/$(basename "$e")"); done
cd "$(dirname "$0")/../.."
v=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
app="$w/image/Lynxi.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"

lipo -create "${exes[@]}" -output "$app/MacOS/lynxi"
sed "s/@VERSION@/$v/g" tools/package/Info.plist > "$app/Info.plist"
plutil -lint "$app/Info.plist"
for l in en fr es de it pt ru zh-Hans ja hi ar; do mkdir "$app/Resources/$l.lproj"; done
cp LICENSE NOTICE "$app/Resources/"

# Icône : toutes les tailles attendues par le Finder.
s="$w/lynxi.iconset"; mkdir "$s"
for n in 16 32 128 256 512; do
  sips -z $n $n assets/logo-source.png --out "$s/icon_${n}x${n}.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) assets/logo-source.png --out "$s/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$s" -o "$app/Resources/lynxi.icns"

# Tor (onglets « autre pays »), pour les deux puces.
tv=$(curl -fsSL --retry 3 https://aus1.torproject.org/torbrowser/update_3/release/downloads.json | plutil -extract version raw -o - -)
echo "Tor Browser $tv"
base="https://dist.torproject.org/torbrowser/$tv"
curl -fsSL --retry 3 "$base/sha256sums-signed-build.txt" -o "$w/sums.txt"
for a in aarch64 x86_64; do
  n="tor-expert-bundle-macos-$a-$tv.tar.gz"
  curl -fsSL --retry 3 "$base/$n" -o "$w/$n"
  (cd "$w" && grep " $n\$" sums.txt | shasum -a 256 -c -)
  mkdir "$w/$a"; tar -xzf "$w/$n" -C "$w/$a"
done
t="$app/Resources/tor"; mkdir "$t"; cp -R "$w/aarch64/data" "$t/data"; rm -f "$t"/data/torrc*
for f in "$w"/aarch64/tor/*; do
  n=$(basename "$f")
  if [ -f "$f" ] && file "$f" | grep -q Mach-O; then lipo -create "$f" "$w/x86_64/tor/$n" -output "$t/$n"; chmod 755 "$t/$n"; fi
done
"$t/tor" --version

# Signature locale (sans compte développeur Apple) : obligatoire sur les puces Apple, mais macOS prévient quand même
# à la première ouverture.
find "$t" -type f -perm +111 -exec codesign --force -s "${SIGN_ID:--}" {} \;
codesign --force -s "${SIGN_ID:--}" "$w/image/Lynxi.app"
codesign --verify --deep --strict --verbose=2 "$w/image/Lynxi.app"

ln -s /Applications "$w/image/Applications"
hdiutil create -volname Lynxi -srcfolder "$w/image" -fs HFS+ -format UDZO -ov "$out/Lynxi-mac.dmg" >/dev/null
ls -lh "$out"
