"""Ouvre et ferme de petites fenêtres (« Se connecter avec Google ») dans le vrai Lynxi, sous Windows (GitHub Actions),
et vérifie que le moteur WebView2 tient bon : s'il s'arrête, toute la fenêtre de Lynxi devient grise.

    python tools/ci/popups.py target/debug/lynxi.exe captures

Ne pas lancer sur ton PC : le profil Lynxi est effacé (refusé hors de GitHub Actions)."""
import ctypes, http.server, json, os, pathlib, shutil, subprocess, sys, threading, time
from ctypes import wintypes

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface le profil de Lynxi.")

EXE, OUT = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
sys.stdout.reconfigure(encoding="utf-8")
u = ctypes.windll.user32
u.FindWindowW.restype = u.GetForegroundWindow.restype = wintypes.HWND
u.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
ctypes.windll.shcore.SetProcessDpiAwareness(2)
GOOGLE = "https://accounts.google.com/v3/signin/identifier?continue=https%3A%2F%2Fwww.google.com%2F&flowName=GlifWebSignIn&flowEntry=ServiceLogin"
hits, failed = [], 0

PAGE = """<!DOCTYPE html><title>Essai</title><style>*{margin:0}body{height:100vh;background:#cde;font:40px sans-serif}</style><p id=p>pret</p>
<script>const q=new URLSearchParams(location.search),url=q.get("u"),how=q.get("how"),say=w=>fetch("/say?"+w);
addEventListener("click",()=>{say("click");const f=how=="tab"?"":"width=500,height=600";
 const w=how=="blank"?open("about:blank","g",f):open(url,"g",f);
 if(how=="blank")setTimeout(()=>{w.location.href=url},300);
 if(how=="opener")setTimeout(()=>w.close(),6000);
 setInterval(()=>{if(w&&w.closed)say("closed")},500)});
setInterval(()=>say("alive"),500);say("ready")</script>"""


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.append(self.path)
        body = {"/": PAGE, "/popup": "<title>Connexion</title><h1>Connexion</h1><input autofocus>"}.get(self.path.split("?")[0], "ok").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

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
        f"[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$i.Save('{f}',[Drawing.Imaging.ImageFormat]::Jpeg)"])


def main_window():
    out = []

    def each(h, _):
        c, r = ctypes.create_unicode_buffer(100), wintypes.RECT()
        u.GetClassNameW(h, c, 100)
        u.GetWindowRect(h, ctypes.byref(r))
        pid = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value == lynxi.pid and u.IsWindowVisible(h) and c.value != "LynxiPopup" and r.right - r.left > 400:
            out.append((h, r))
        return True

    u.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)(each), 0)
    return out[0] if out else None


def click(h, r):
    u.SetForegroundWindow(h)
    time.sleep(0.3)
    u.SetCursorPos((r.left + r.right) // 2, r.top + (r.bottom - r.top) * 3 // 4)
    time.sleep(0.2)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(4, 0, 0, 0, 0)


def press(*keys):
    for key in keys:
        u.keybd_event(key, 0, 0, 0)
    for key in reversed(keys):
        u.keybd_event(key, 0, 2, 0)
    time.sleep(0.05)


def engine():
    """Processus principal de WebView2 : celui que lynxi.exe a lancé."""
    out = subprocess.run(["powershell", "-NoProfile", "-Command",
        f"(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe' and ParentProcessId={lynxi.pid}\").ProcessId"], capture_output=True, text=True).stdout
    return sorted(out.split())


def start(url):
    global lynxi, log
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    time.sleep(1)
    data = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Lynxi"
    shutil.rmtree(data, ignore_errors=True)
    (data / "profil").mkdir(parents=True, exist_ok=True)
    (data / "profil" / "settings.json").write_text(json.dumps({"language": "fr", "welcomed": True, "default_prompt": False}))
    hits.clear()
    log = OUT / "lynxi.log"
    with open(log, "w") as f:
        lynxi = subprocess.Popen([EXE, url], stdout=f, stderr=f)


# (nom, adresse de la petite fenêtre, façon de l'ouvrir, attente avant de la fermer, écrire dedans ?, façon de la fermer)
CASES = [
    ("local-croix", None, "", 3, False, "x"),
    ("google-croix", GOOGLE, "", 6, False, "x"),
    ("google-ecrire-croix", GOOGLE, "", 6, True, "x"),
    ("google-pendant-chargement", GOOGLE, "", 0.5, False, "x"),
    ("google-ferme-par-la-page", GOOGLE, "opener", 9, True, ""),
    ("google-blank-croix", GOOGLE, "blank", 6, True, "x"),
    ("google-alt-f4", GOOGLE, "", 6, True, "altf4"),
    ("google-onglet", GOOGLE, "tab", 6, True, "ctrlw"),
]
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
PORT = server.server_address[1]
threading.Thread(target=server.serve_forever, daemon=True).start()

for name, url, how, delay, write, end in CASES:
    from urllib.parse import quote
    start(f"http://127.0.0.1:{PORT}/?how={how}&u={quote(url or '/popup', safe='')}")
    if not wait(lambda: "/say?ready" in hits, 40):
        failed += 1
        print(f"FAILED  {name}: page not opened", flush=True)
        shot(name + "-echec")
        continue
    time.sleep(2)
    before = engine()
    click(*main_window())
    popup = wait(lambda: u.FindWindowW("LynxiPopup", None), 8) if how != "tab" else main_window()[0]
    time.sleep(delay)
    if write:
        r = wintypes.RECT()
        u.GetWindowRect(popup, ctypes.byref(r))
        if how != "opener":
            click(popup, r)
        for c in "ESSAI":
            press(ord(c))
        time.sleep(1)
    shot(name + "-1-ouverte")
    if end == "x":
        u.PostMessageW(popup, 0x112, 0xF060, 0)
    elif end == "altf4":
        press(0x12, 0x73)
    elif end == "ctrlw":
        press(0x11, 0x57)
    time.sleep(4)
    shot(name + "-2-fermee")
    hits.clear()
    time.sleep(2)
    after, alive = engine(), "/say?alive" in hits
    ok = bool(popup) and before == after and alive and lynxi.poll() is None
    failed += not ok
    print(f"{'OK     ' if ok else 'FAILED '} {name}: popup={bool(popup)} engine {before} -> {after} page alive={alive} closed={'/say?closed' in hits} exit={lynxi.poll()}")
    print("   log:", log.read_text(encoding="utf-8", errors="replace")[-1500:], flush=True)

subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
sys.exit(1 if failed else 0)
