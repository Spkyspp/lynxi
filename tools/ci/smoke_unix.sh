#!/usr/bin/env bash
# Mac et Linux : Lynxi démarre-t-il, et reste-t-il ouvert ? Prend une capture d'écran.
#   tools/ci/smoke_unix.sh <programme> <capture.png> [adresse…]
# Sous Linux, à lancer dans un écran virtuel (xvfb-run). Le profil est neuf et jetable.
set -u
exe=$1; shot=$2; shift 2
home=$(mktemp -d)
log="${shot%.png}.log"
HOME="$home" LOCALAPPDATA="$home/data" "$exe" "$@" > "$log" 2>&1 &
pid=$!
sleep "${SMOKE_WAIT:-15}"
if ! kill -0 "$pid" 2>/dev/null; then
  wait "$pid"; echo "::error::Lynxi s'est fermé au démarrage (code $?)"; tail -50 "$log"; exit 1
fi
if [ "$(uname)" = Darwin ]; then screencapture -x "$shot" || echo "::warning::capture d'écran refusée"
else import -window root "$shot"; fi
echo "Lynxi tourne (pid $pid)"; tail -20 "$log"
kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
exit 0
