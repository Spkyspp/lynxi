"""Essaie le clic droit de Lynxi sur un vrai Windows (GitHub Actions) : clic droit sur un lien, première
ligne du menu, et la page du lien doit s'ouvrir dans un nouvel onglet de la même fenêtre.

    python tools/ci/context_menu.py target/release/lynxi.exe captures

Ne pas lancer sur ton PC : le profil Lynxi est effacé avant chaque essai (refusé hors de GitHub Actions)."""
import ctypes, http.server, os, pathlib, shutil, subprocess, sys, threading, time
from ctypes import wintypes

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface le profil de Lynxi.")

EXE, OUT = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
sys.stdout.reconfigure(encoding="utf-8")
u = ctypes.windll.user32
ctypes.windll.shcore.SetProcessDpiAwareness(2)
hits = []

# « utm_source » : Lynxi nettoie l'adresse, comme « pp » sur YouTube. « preview » imite l'aperçu de YouTube :
# une vidéo posée par-dessus la miniature, sans lien autour d'elle.
PAGE = """<!DOCTYPE html><title>Essai</title><style>*{margin:0}body{height:100vh;overflow:hidden}
.b{position:relative;height:33.3vh;background:#cde}.b a,.b video{position:absolute;inset:0;width:100%;height:100%;display:block}</style>
<div class=b><a href="/watch?v=link&utm_source=x">lien</a></div>
<div class=b><a href="/watch?v=preview&utm_source=x">miniature</a><video muted autoplay></video></div>
<div class=b><a href="/watch?v=inside&utm_source=x"><video muted autoplay></video></a></div>
<script>const c=document.createElement("canvas"),x=c.getContext("2d");setInterval(()=>{x.fillStyle="hsl("+Date.now()/9%360+",60%,60%)";x.fillRect(0,0,300,150)},60);
document.querySelectorAll("video").forEach(v=>v.srcObject=c.captureStream(20));setTimeout(()=>fetch("/ready"),1500);
addEventListener("contextmenu",e=>fetch("/menu?on="+e.target.tagName))</script>"""
SHOWN = """<!DOCTYPE html><title>Ouvert</title><h1>Ouvert</h1><script>
setTimeout(()=>fetch("/shown"+location.search+"&state="+document.visibilityState),700)</script>"""


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/favicon.ico":
            hits.append(self.path)
        body = (PAGE if self.path == "/" else SHOWN if self.path.startswith("/watch") else "ok").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


def wait(what, seconds):
    end = time.time() + seconds
    while time.time() < end:
        found = next((h for h in hits if h.startswith(what)), None)
        if found:
            return found
        time.sleep(0.1)


def windows():
    """Fenêtres visibles de Lynxi et de WebView2 : (poignée, titre, rectangle)."""
    out = []

    def each(h, _):
        pid = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        r = wintypes.RECT()
        u.GetWindowRect(h, ctypes.byref(r))
        if u.IsWindowVisible(h) and r.right - r.left > 300 and r.bottom - r.top > 300:
            t = ctypes.create_unicode_buffer(200)
            u.GetWindowTextW(h, t, 200)
            p = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
            n, size = ctypes.create_unicode_buffer(500), wintypes.DWORD(500)
            ctypes.windll.kernel32.QueryFullProcessImageNameW(p, 0, n, ctypes.byref(size))
            ctypes.windll.kernel32.CloseHandle(p)
            if os.path.basename(n.value).lower() in ("lynxi.exe", "msedgewebview2.exe"):
                out.append((h, t.value, (r.left, r.top, r.right, r.bottom)))
        return True

    u.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)(each), 0)
    return out


def shot(name):
    subprocess.run(["powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
        "$b=[Windows.Forms.SystemInformation]::VirtualScreen;$i=New-Object Drawing.Bitmap $b.Width,$b.Height;"
        "[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$i.Save('" + str(OUT / (name + ".png")) + "')"])


def show_menu(x, y):
    """Image du menu écrite dans le journal (base64), pour la voir sans télécharger les captures."""
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Drawing;"
        f"$i=New-Object Drawing.Bitmap 420,420;[Drawing.Graphics]::FromImage($i).CopyFromScreen({x - 60},{max(y - 120, 0)},0,0,$i.Size);"
        "$m=New-Object IO.MemoryStream;$i.Save($m,[Drawing.Imaging.ImageFormat]::Jpeg);[Convert]::ToBase64String($m.ToArray())"],
        capture_output=True, text=True).stdout.strip()
    print("  menu data:image/jpeg;base64," + out)


def key(vk):
    u.keybd_event(vk, 0, 0, 0)
    time.sleep(0.05)
    u.keybd_event(vk, 0, 2, 0)
    time.sleep(0.25)


def click(x, y, down, up):
    u.SetCursorPos(x - 5, y - 5)
    time.sleep(0.2)
    u.SetCursorPos(x, y)
    time.sleep(0.6)
    u.mouse_event(down, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(up, 0, 0, 0, 0)


def run(name, band, button, port):
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    time.sleep(1.5)
    shutil.rmtree(os.path.join(os.environ["LOCALAPPDATA"], "Lynxi"), ignore_errors=True)
    hits.clear()
    log = open(OUT / (name + ".log"), "w+", encoding="utf-8", errors="replace")
    subprocess.Popen([EXE, f"http://127.0.0.1:{port}/"], stdout=log, stderr=log)
    if not wait("/ready", 40):
        shot(name + "-start")
        return f"page never loaded, requests {hits}"
    before = windows()
    h, _, (l, t, r, b) = before[0]
    u.SetForegroundWindow(h)
    top = t + 90 * u.GetDpiForWindow(h) // 96
    x, y = (l + r) // 2, top + (b - top) * (2 * band + 1) // 6
    if button == "right":
        click(x, y, 8, 16)
        time.sleep(1.5)
        shot(name + "-menu")
        show_menu(x, y)
        key(0x28)  # flèche bas : première ligne du menu
        key(0x0D)
    else:
        click(x, y, 32, 64)
    got = wait("/shown", 8)
    time.sleep(0.5)
    shot(name + "-after")
    print("".join("  | " + l for l in (OUT / (name + ".log")).read_text("utf-8", "replace").splitlines(True) if "menu" in l))
    print(f"  requests {hits}\n  windows before {before}\n  windows after  {windows()}")
    if not got:
        return "the link did not open"
    if "state=visible" not in got or "utm_" in got:
        return f"unexpected page state: {got}"
    if len(windows()) != len(before):
        return "opened in a separate window instead of a tab"


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
threading.Thread(target=server.serve_forever, daemon=True).start()
bad = 0
for case in [("link", 0, "right"), ("preview", 1, "right"), ("inside", 2, "right"), ("middle", 0, "middle")]:
    print(case[0])
    err = run(*case, server.server_address[1])
    print("  " + (f"FAILED: {err}" if err else "OK"), flush=True)
    bad += bool(err)
subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
sys.exit(1 if bad else 0)
