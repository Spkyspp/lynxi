#!/usr/bin/env python3
"""Mac et Linux : lance Lynxi avec un profil neuf sur une petite page de test et vérifie ce qu'il laisse passer.

    python3 tools/ci/essai_unix.py <programme> <capture.png>

Il faut « 127.0.0.1 securepubads.doubleclick.net cdn.exemple-propre.com » dans /etc/hosts.
Sous Linux, à lancer dans un écran virtuel (xvfb-run).
"""
import base64, http.server, os, pathlib, subprocess, sys, tempfile, threading, time

PORT, SIZE, ROUND = 8099, 6 << 20, 6
exe, shot = os.path.abspath(sys.argv[1]), sys.argv[2]
hits = []  # (tour, hôte, chemin, cookie)
result = {}
turn = 0

PAGE = """<!doctype html><title>Essai</title><h1>Page de test</h1><p id=r></p>
<script src="http://securepubads.doubleclick.net:%(p)d/pub.js?%(n)d"></script>
<script src="http://cdn.exemple-propre.com:%(p)d/propre.js?%(n)d"></script>
<a id=dl download="essai.dat" href="/gros">fichier</a>
<script>
r.textContent = `tour %(n)d, pub : ${!!window.PUB}, script normal : ${!!window.PROPRE}`;
fetch(`/fini?n=%(n)d&pub=${!!window.PUB}&propre=${!!window.PROPRE}`);
if (%(n)d == 3) setTimeout(() => dl.click(), 500);
if (%(n)d < 40) setTimeout(() => location.reload(), %(r)d000);
</script>"""


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        global turn
        path = self.path.split("?")[0]
        code, kind, body, extra = 200, "text/plain", b"ok", {"Cache-Control": "no-store"}
        if path == "/page":
            turn += 1
            kind, body = "text/html; charset=utf-8", (PAGE % {"p": PORT, "n": turn, "r": ROUND}).encode()
        elif path == "/pub.js":
            kind, body = "application/javascript", b"window.PUB = 1"
        elif path == "/propre.js":
            kind, body = "application/javascript", b"window.PROPRE = 1"
        elif path == "/gros":
            kind, (a, z) = "application/octet-stream", (0, SIZE - 1)
            if self.headers.get("Range"):
                x, y = self.headers["Range"].split("=")[1].split("-")
                a, z, code = int(x), int(y or z), 206
                extra["Content-Range"] = f"bytes {a}-{z}/{SIZE}"
            body = b"a" * (z - a + 1)
            extra |= {"Accept-Ranges": "bytes", "ETag": '"1"', "Content-Disposition": 'attachment; filename="essai.dat"'}
        elif path == "/fini":
            result[turn] = self.path.split("?")[1]
        hits.append((turn, self.headers.get("Host", "").split(":")[0], path, self.headers.get("Cookie")))
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Set-Cookie", "essai=1; Path=/")
        for k, v in extra.items():
            self.send_header(k, v)
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *a):
        pass


srv = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H)
threading.Thread(target=srv.serve_forever, daemon=True).start()

mac = sys.platform == "darwin"
home = tempfile.mkdtemp()
# Mac : le trousseau est cherché dans le dossier personnel, qui doit donc rester le vrai.
env = {k: v for k, v in os.environ.items() if k.lower() not in ("http_proxy", "https_proxy", "all_proxy")}
env["LOCALAPPDATA"] = home + "/data"
if not mac:
    env["HOME"] = home
downloads = pathlib.Path(env["HOME"]) / "Downloads"
log = open(shot.rsplit(".", 1)[0] + ".log", "wb")
app = subprocess.Popen([exe, f"http://127.0.0.1:{PORT}/page"], env=env, stdout=log, stderr=log)

errors = []
want = lambda: turn >= 4 and "pub=false" in result.get(turn, "") and (downloads / "essai.dat").exists()
end = time.time() + 100
while time.time() < end and app.poll() is None and not want():
    time.sleep(1)
time.sleep(2)

if mac:
    subprocess.run(["screencapture", "-x", shot])
    subprocess.run(["sips", "-Z", "1100", "-s", "format", "jpeg", "-s", "formatOptions", "45", shot, "--out", "/tmp/vue.jpg"], capture_output=True)
else:
    subprocess.run(["import", "-window", "root", shot])
    subprocess.run(["convert", shot, "-resize", "1100x", "-quality", "45", "/tmp/vue.jpg"])

if app.poll() is not None:
    errors.append(f"Lynxi s'est fermé tout seul (code {app.returncode})")
last = max(result, default=0)
if not last:
    errors.append("la page de test ne s'est jamais affichée")
else:
    if "propre=true" not in result[last]:
        errors.append("un script normal est bloqué")
    if "pub=false" not in result[last]:
        errors.append("la pub passe")
    if any(c for t, h, p, c in hits if p == "/propre.js" and t > 2):
        errors.append("un autre site reçoit ses cookies")
    f = downloads / "essai.dat"
    if not f.exists() or f.stat().st_size != SIZE:
        print("demandes du fichier :", [(t, c) for t, h, q, c in hits if q == "/gros"], "liste :", *[p.read_text()[:500] for p in pathlib.Path(home).rglob("downloads.json")])
        errors.append(f"téléchargement absent ou incomplet dans {downloads} : {[x.name for x in downloads.glob('*')][:20]}")
first = next((n for n in sorted(result) if "pub=false" in result[n]), None)
print(f"{last} tours, pubs bloquées dès le tour {first}")
app.terminate()
try:
    app.wait(5)
except subprocess.TimeoutExpired:
    app.kill()
log.close()
print(open(log.name, errors="replace").read()[-6000:])
if os.environ.get("VUE") and os.path.exists("/tmp/vue.jpg"):
    # Capture lisible depuis le journal, sans télécharger l'archive.
    print("VUE:" + base64.b64encode(open("/tmp/vue.jpg", "rb").read()).decode())
for e in errors:
    print("::error::" + e)
sys.exit(bool(errors))
