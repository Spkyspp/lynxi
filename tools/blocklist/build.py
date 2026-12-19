#!/usr/bin/env python3
"""Regénère assets/blocklist.txt.z (liste du bloqueur de pubs, compressée dans l'exécutable).

    python3 tools/blocklist/build.py

Sources (licences compatibles Apache-2.0, citées dans NOTICE) :
  - StevenBlack/hosts, liste « unified » (MIT)
  - 1Hosts Lite (MPL-2.0) : https://github.com/badmojr/1Hosts
  - extra.txt : régies NSFW / pop-unders ajoutées à la main
  - allow.txt : domaines jamais bloqués

Un domaine bloque aussi ses sous-domaines (src/adblock.rs) : les sous-domaines d'un domaine
déjà présent sont retirés pour garder le fichier petit.
"""
import os, re, sys, urllib.request, zlib

SOURCES = [
    "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts",
    "https://raw.githubusercontent.com/badmojr/1Hosts/master/Lite/domains.txt",
]
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "assets", "blocklist.txt.z")
VALID = re.compile(r"[a-z0-9_-]+(\.[a-z0-9_-]+)+")
SKIP = {"localhost", "localhost.localdomain", "local", "broadcasthost", "0.0.0.0", "ip6-localhost"}


def domains(text):
    for line in text.splitlines():
        parts = line.split("#")[0].split()
        if not parts:
            continue
        d = parts[1] if len(parts) > 1 and parts[0] in ("0.0.0.0", "127.0.0.1") else parts[0]
        d = d.lower().rstrip(".")
        if d not in SKIP and VALID.fullmatch(d) and not d.replace(".", "").isdigit():
            yield d


def local(name):
    with open(os.path.join(HERE, name), encoding="utf-8") as f:
        return set(domains(f.read()))


def main():
    found = set()
    for url in SOURCES:
        with urllib.request.urlopen(url, timeout=60) as r:
            got = set(domains(r.read().decode("utf-8", "replace")))
        print(f"{len(got):>8}  {url}")
        found |= got
    found |= local("extra.txt")
    allow = local("allow.txt")
    found -= allow
    # Sous-domaines d'un domaine déjà bloqué : inutiles. Un parent d'un domaine autorisé ne
    # doit pas non plus le bloquer par ricochet.
    def covered(d):
        p = d.split(".")
        return any(".".join(p[i:]) in found for i in range(1, len(p) - 1))
    bad_parents = {".".join(a.split(".")[i:]) for a in allow for i in range(1, a.count("."))}
    final = sorted(d for d in found if not covered(d) and d not in bad_parents)
    data = ("\n".join(final) + "\n").encode()
    with open(OUT, "wb") as f:
        f.write(zlib.compress(data, 9))
    print(f"{len(final):>8}  domaines -> {os.path.relpath(OUT)} ({os.path.getsize(OUT) // 1024} Ko)")


if __name__ == "__main__":
    sys.exit(main())
