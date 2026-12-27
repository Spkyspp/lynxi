"""Ouvre et ferme de petites fenêtres (« Se connecter avec Google ») dans le vrai Lynxi, sous Windows (GitHub Actions),
et vérifie que le moteur WebView2 tient bon : s'il s'arrête, toute la fenêtre de Lynxi devient grise.

    python tools/ci/popups.py target/debug/lynxi.exe captures [part/parts]

Ne pas lancer sur ton PC : le profil Lynxi est effacé (refusé hors de GitHub Actions)."""
import base64, ctypes, http.server, json, os, pathlib, shutil, subprocess, sys, threading, time
from ctypes import wintypes
from urllib.parse import quote

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface le profil de Lynxi.")

EXE, OUT = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2])
PART, PARTS = map(int, (sys.argv[3] if len(sys.argv) > 3 else "0/1").split("/"))
OUT.mkdir(parents=True, exist_ok=True)
sys.stdout.reconfigure(encoding="utf-8")
u, k = ctypes.windll.user32, ctypes.windll.kernel32
u.GetForegroundWindow.restype = wintypes.HWND
u.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
ctypes.windll.shcore.SetProcessDpiAwareness(2)
GOOGLE = "https://accounts.google.com/v3/signin/identifier?continue=https%3A%2F%2Fwww.google.com%2F&flowName=GlifWebSignIn&flowEntry=ServiceLogin"
hits, failed = [], 0

PAGE = """<!DOCTYPE html><title>Essai</title><style>*{margin:0}body{height:100vh;background:#cde;font:40px sans-serif}</style><p id=p>pret</p>
<script>const q=new URLSearchParams(location.search),url=q.get("u"),how=q.get("how"),say=w=>fetch("/say?"+w);
addEventListener("click",()=>{say("click");
 if(how=="fedcm")return navigator.credentials.get({mediation:"required",identity:{mode:"active",context:"signin",providers:[{configURL:"https://accounts.google.com/gsi/fedcm.json",clientId:"1.apps.googleusercontent.com",nonce:"1"}]}}).then(r=>say("fedcm=ok"),e=>say("fedcm="+encodeURIComponent(e)));
 const f=how=="tab"?"":"width=500,height=600";
 const w=how=="blank"?open("about:blank","g",f):open(url,"g",f);
 if(how=="blank")setTimeout(()=>{w.location.href=url},300);
 if(how=="opener")setTimeout(()=>w.close(),6000);
 setInterval(()=>{if(w&&w.closed)say("closed")},500)});
setInterval(()=>say("alive"),500);say("ready")</script>"""


# Clé d'accès (passkey), comme la page de connexion de Google : la demande est encore en attente quand l'onglet se ferme.
PASSKEY = """<!DOCTYPE html><title>Cle</title><h1>Cle</h1><input autocomplete="username webauthn" autofocus><script>
navigator.credentials.get({mediation:location.search.slice(1)=="conditional"?"conditional":"optional",publicKey:{challenge:new Uint8Array(32),rpId:"localhost",userVerification:"preferred"}})
.then(()=>fetch("/say?passkey=ok"),e=>fetch("/say?passkey="+encodeURIComponent(e)));
PublicKeyCredential.isConditionalMediationAvailable().then(r=>fetch("/say?conditional="+r))</script>"""


# Envois au moment où la page se ferme, comme en font beaucoup de sites.
BEACON = """<!DOCTYPE html><title>Envoi</title><h1>Envoi</h1><script>for(const e of ["pagehide","visibilitychange","unload"])addEventListener(e,()=>{
navigator.sendBeacon("/say?beacon="+e,"x");fetch("/say?keepalive="+e,{keepalive:true,method:"POST",body:"x"})})</script>"""


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.append(self.path)
        body = {"/": PAGE, "/passkey": PASSKEY, "/beacon": BEACON, "/popup": "<title>Connexion</title><h1>Connexion</h1><input autofocus>"}.get(self.path.split("?")[0], "ok").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.do_GET()

    def log_message(self, *a):
        pass


def wait(test, seconds):
    end = time.time() + seconds
    while time.time() < end:
        r = test()
        if r:
            return r
        time.sleep(0.1)


def shot(name):
    f = OUT / (name + ".jpg")
    subprocess.run(["powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
        "$b=[Windows.Forms.SystemInformation]::VirtualScreen;$i=New-Object Drawing.Bitmap $b.Width,$b.Height;"
        "[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$s=New-Object Drawing.Bitmap $i,($b.Width*0.5),($b.Height*0.5);"
        f"$s.Save('{f}',[Drawing.Imaging.ImageFormat]::Jpeg)"])
    if f.exists():
        # Dans le journal, pour la voir sans télécharger les captures.
        print(f"image {name} data:image/jpeg;base64," + base64.b64encode(f.read_bytes()).decode())


def info(h):
    """(classe, titre, programme, rectangle) d'une fenêtre."""
    c, t, r, pid = ctypes.create_unicode_buffer(100), ctypes.create_unicode_buffer(200), wintypes.RECT(), wintypes.DWORD()
    u.GetClassNameW(h, c, 100)
    u.GetWindowTextW(h, t, 200)
    u.GetWindowRect(h, ctypes.byref(r))
    u.GetWindowThreadProcessId(h, ctypes.byref(pid))
    p = k.OpenProcess(0x1000, False, pid)
    n, size = ctypes.create_unicode_buffer(500), wintypes.DWORD(500)
    k.QueryFullProcessImageNameW(p, 0, n, ctypes.byref(size))
    k.CloseHandle(p)
    return c.value, t.value, os.path.basename(n.value).lower(), (r.left, r.top, r.right, r.bottom)


def windows():
    """Fenêtres visibles de Lynxi et de WebView2."""
    out = {}

    def each(h, _):
        i = info(h)
        if u.IsWindowVisible(h) and i[2] in ("lynxi.exe", "msedgewebview2.exe") and i[3][2] - i[3][0] > 200 and i[3][3] - i[3][1] > 200:
            out[h] = i
        return True

    u.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)(each), 0)
    return out


def mouse(x, y):
    u.SetCursorPos(int(x), int(y))
    time.sleep(0.2)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(4, 0, 0, 0, 0)


def click(h):
    u.SetForegroundWindow(h)
    time.sleep(0.3)
    l, t, r, b = info(h)[3]
    mouse((l + r) / 2, t + (b - t) * 3 / 4)


def press(*keys):
    for key in keys:
        u.keybd_event(key, 0, 0, 0)
    for key in reversed(keys):
        u.keybd_event(key, 0, 2, 0)
    time.sleep(0.05)


def engine():
    """Processus principal de WebView2 (les autres ont un argument --type=)."""
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process | "
        "Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -match 'Lynxi' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.ProcessId }"],
        capture_output=True, text=True).stdout
    return sorted(out.split())


def start(url, settings={}):
    global lynxi, log
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    time.sleep(1)
    data = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Lynxi"
    shutil.rmtree(data, ignore_errors=True)
    (data / "profil").mkdir(parents=True, exist_ok=True)
    (data / "profil" / "settings.json").write_text(json.dumps({"language": "fr", "welcomed": True, "default_prompt": False, **settings}))
    hits.clear()
    log = OUT / "lynxi.log"
    with open(log, "w") as f:
        lynxi = subprocess.Popen([EXE, url], stdout=f, stderr=f)


# (nom, adresse de la petite fenêtre, façon de l'ouvrir, attente avant de la fermer, écrire dedans ?, façon de la fermer)
CASES = [
    ("fedcm-croix", "", "fedcm", 5, False, "mouse"),
    ("fedcm-ecrire-croix", "", "fedcm", 5, True, "mouse"),
    ("local-alt-f4", "/popup", "", 3, True, "altf4"),
    ("google-souris", GOOGLE, "", 6, False, "mouse"),
    ("google-ecrire-souris", GOOGLE, "", 6, True, "mouse"),
    ("google-pendant-chargement", GOOGLE, "", 0.5, False, "x"),
    ("google-ferme-par-la-page", GOOGLE, "opener", 9, False, ""),
    ("google-blank-croix", GOOGLE, "blank", 6, True, "mouse"),
    ("google-alt-f4", GOOGLE, "", 6, False, "altf4"),
    ("google-onglet", GOOGLE, "tab", 6, True, "ctrlw"),
]
# Onglets ouverts depuis la page puis fermés avec leur croix : (nom, adresse, attente, s'arrêter sur la croix avant de cliquer ?).
# S'arrêter dessus affiche l'aperçu de l'onglet et en prend une miniature juste avant qu'il se ferme.
TABS = [
    ("onglet-google", GOOGLE, 6, False),
    ("onglet-google-apercu", GOOGLE, 6, True),
    ("onglet-cle-acces-proposee", "/passkey?conditional", 3, False),
    ("onglet-cle-acces-demandee", "/passkey?required", 5, False),
    ("onglet-google-compte", "https://myaccount.google.com/", 6, True),
    ("onglet-local-apercu", "/popup", 2, True),
]
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
PORT = server.server_address[1]
threading.Thread(target=server.serve_forever, daemon=True).start()

for name, url, how, delay, write, end in [] if os.environ.get("ONLY") == "tabs" else CASES[PART::PARTS]:
    start(f"http://localhost:{PORT}/?how={how}&u={quote(url, safe='')}")
    if not wait(lambda: "/say?ready" in hits, 40):
        failed += 1
        print(f"FAILED  {name}: page not opened", flush=True)
        shot(name + "-echec")
        continue
    time.sleep(2)
    main = next(iter(windows()))
    u.ShowWindow(main, 3)  # agrandie
    time.sleep(1)
    before, old = engine(), windows()
    click(main)
    popup = main if how == "tab" else wait(lambda: next((h for h in windows() if h not in old), None), 10)
    print(name, "popup:", popup and info(popup))
    time.sleep(delay)
    if popup:
        if write:
            click(popup)
            for c in "ESSAI":
                press(ord(c))
            time.sleep(1)
        shot(name + "-1-ouverte")
        print("   in front:", info(u.GetForegroundWindow()))
        l, t, r, b = info(popup)[3]
        if end == "mouse":
            mouse(r - 28, t + 16)
        elif end == "x":
            u.PostMessageW(popup, 0x112, 0xF060, 0)
        elif end == "altf4":
            press(0x12, 0x73)
        elif end == "ctrlw":
            press(0x11, 0x57)
    time.sleep(4)
    shot(name + "-2-fermee")
    told = [h for h in hits if "fedcm" in h or "closed" in h][:1]
    hits.clear()
    time.sleep(2)
    after, alive = engine(), "/say?alive" in hits
    gone = how == "tab" or popup not in windows()
    ok = bool(popup) and gone and bool(before) and before == after and alive and lynxi.poll() is None
    failed += not ok
    print(f"{'OK     ' if ok else 'FAILED '} {name}: closed={gone} engine {before} -> {after} page alive={alive} said={told} exit={lynxi.poll()}")
    print("   log:", log.read_text(encoding="utf-8", errors="replace")[-1500:], flush=True)

def trials():
    """Avec et sans la correction, sur la même machine : (« rien » = sans, adresse, façon d'ouvrir, nombre de fois)."""
    sets = [
        [("rien", GOOGLE, "tab", 2), ("", GOOGLE, "tab", 7)],
        [("rien", "/beacon", "tab", 3), ("", "/beacon", "tab", 3), ("", GOOGLE, "tab", 4)],
        [("rien", GOOGLE, "", 3), ("", GOOGLE, "", 5)],
        [("rien", "/passkey?conditional", "tab", 3), ("", GOOGLE, "tab", 4), ("rien", GOOGLE, "tab", 2)],
    ][PART]
    for what, url, how, n in sets:
        os.environ["LYNXI_TRY"] = what
        start(f"http://localhost:{PORT}/?how={how}&u={quote(url, safe='')}")
        wait(lambda: "/say?ready" in hits, 40)
        time.sleep(2)
        main = next(iter(windows()))
        u.ShowWindow(main, 3)
        time.sleep(1)
        stops, titles = [], []
        for i in range(n):
            before, old = engine(), windows()
            click(main)
            time.sleep(6 if url == GOOGLE else 2.5)
            x, y = 460, 22
            if how != "tab":
                l, t, r, b = next(w[3] for h, w in windows().items() if h not in old)
                x, y = r - 28, t + 16
            else:
                titles.append(info(main)[1])
            mouse(x, y)
            time.sleep(4)
            stops.append(before != engine() or len(windows()) != 1)
        said = sorted({h for h in hits if "beacon=" in h or "keepalive=" in h})
        print(f"TRIAL {what or 'corrige'} {url[:40]} {how}: engine stopped {stops} titles={titles} said={said}")
        print("   log:", log.read_text(encoding="utf-8", errors="replace")[-1500:], flush=True)


if os.environ.get("ONLY") == "trials":
    trials()
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    sys.exit(0)


def tab_cases():
    global failed
    for name, url, delay, rest in TABS[PART::PARTS]:
        start(f"http://localhost:{PORT}/?how=tab&u={quote(url, safe='')}")
        wait(lambda: "/say?ready" in hits, 40)
        time.sleep(2)
        main = next(iter(windows()))
        u.ShowWindow(main, 3)
        time.sleep(1)
        before, titles = engine(), []
        for i in range(4):
            click(main)
            time.sleep(delay)
            titles.append(info(main)[1])
            if i == 0:
                shot(name + "-1-ouvert")
            # Croix du deuxième onglet, fenêtre agrandie.
            u.SetCursorPos(460, 22)
            time.sleep(0.75 if rest else 0.05)
            mouse(460, 22)
            time.sleep(2)
        titles.append(info(main)[1])
        shot(name + "-2-ferme")
        told = [h for h in hits if "passkey=" in h or "conditional=" in h]
        hits.clear()
        time.sleep(2)
        after, alive = engine(), "/say?alive" in hits
        ok = bool(before) and before == after and alive and lynxi.poll() is None and titles[-1].startswith("Essai")
        failed += not ok
        print(f"{'OK     ' if ok else 'FAILED '} {name}: engine {before} -> {after} page alive={alive} titles={titles} said={told} exit={lynxi.poll()}")
        print("   log:", log.read_text(encoding="utf-8", errors="replace")[-2500:], flush=True)


tab_cases()
if PART:
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    sys.exit(1 if failed else 0)

# Le moteur s'arrête pour une autre raison : toutes les fenêtres et leurs pages doivent revenir toutes seules, deux fois
# de suite, puis l'onglet se ferme normalement.
start(f"http://localhost:{PORT}/?how=tab&u=/popup")
wait(lambda: "/say?ready" in hits, 40)
time.sleep(3)
main = next(iter(windows()))
click(main)  # un deuxième onglet
time.sleep(3)
press(0x11, 0x09)  # Ctrl+Tab : retour à la page
time.sleep(2)
press(0x11, 0x4E)  # Ctrl+N : deuxième fenêtre
time.sleep(5)
shot("moteur-0-avant")
for n in (1, 2):
    before = engine()
    hits.clear()
    for pid in before:
        subprocess.run(f"taskkill /F /PID {pid}", shell=True, capture_output=True)
    back = wait(lambda: "/say?ready" in hits, 30)
    time.sleep(5)
    shot(f"moteur-{n}-deuxieme-fenetre")
    after, left = engine(), windows()
    ok = bool(before and back and after) and not set(before) & set(after) and len(left) == 2 and lynxi.poll() is None
    failed += not ok
    print(f"{'OK     ' if ok else 'FAILED '} engine killed ({n}), Lynxi brings everything back: {before} -> {after} page={back} windows={[w[1] for w in left.values()]} exit={lynxi.poll()}")
u.SetForegroundWindow(main)
time.sleep(1.5)
shot("moteur-3-premiere-fenetre")
press(0x11, 0x57)  # Ctrl+W
time.sleep(3)
shot("moteur-4-onglet-ferme")
closed = lynxi.poll() is None and not info(main)[1].startswith("Essai")
failed += not closed
print(f"{'OK     ' if closed else 'FAILED '} tab closed after that: {info(main)[1]}")
print("   log:", log.read_text(encoding="utf-8", errors="replace")[-2500:], flush=True)

subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
sys.exit(1 if failed else 0)
