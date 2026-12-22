"""Parcourt l'installateur de Lynxi sur un vrai Windows (GitHub Actions) : pages de confidentialité dans chaque
langue, puis effet des deux cases sur Lynxi.

    python tools/ci/installer.py installer/Lynxi-Setup.exe captures

Ne pas lancer sur ton PC : Lynxi et son profil y sont effacés (refusé hors de GitHub Actions)."""
import ctypes, os, pathlib, shutil, subprocess, sys, time, winreg
from ctypes import wintypes

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface Lynxi et son profil.")

SETUP, OUT = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
sys.stdout.reconfigure(encoding="utf-8")
LOCAL = pathlib.Path(os.environ["LOCALAPPDATA"])
APP, DATA = LOCAL / "Programs" / "Lynxi", LOCAL / "Lynxi"
LANGS = ["English", "Français", "Español", "Deutsch", "Italiano", "Português", "Русский", "中文", "日本語", "हिन्दी", "العربية"]
u = ctypes.windll.user32
u.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, ctypes.c_void_p]
u.SendMessageW.restype = ctypes.c_ssize_t
u.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
u.GetDlgItem.restype = wintypes.HWND
u.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
ctypes.windll.shcore.SetProcessDpiAwareness(2)
PROC = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)


def text(h):
    b = ctypes.create_unicode_buffer(2000)
    u.SendMessageW(h, 0x000D, 2000, b)  # WM_GETTEXT
    return b.value


def cls(h):
    b = ctypes.create_unicode_buffer(80)
    u.GetClassNameW(h, b, 80)
    return b.value


def dialogs(pid):
    out = []

    def each(h, _):
        p = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and u.IsWindowVisible(h) and cls(h) == "#32770":
            out.append(h)
        return True

    u.EnumWindows(PROC(each), 0)
    return out


def children(h):
    out = []

    def each(c, _):
        if u.IsWindowVisible(c):
            out.append(c)
        return True

    u.EnumChildWindows(h, PROC(each), 0)
    return out


def until(f, seconds=20, main=None):
    end = time.time() + seconds
    while time.time() < end:
        r = f()
        if r:
            return r
        time.sleep(0.1)
    if main:
        shot(main, "stuck")
    raise SystemExit("timeout, see the last lines and the image « stuck »")


def press(h):
    u.PostMessageW(h, 0x0111, 1, u.GetDlgItem(h, 1))  # WM_COMMAND : clic sur Suivant / OK


def shot(h, name):
    u.SetForegroundWindow(h)
    time.sleep(0.4)
    r = wintypes.RECT()
    u.GetWindowRect(h, ctypes.byref(r))
    w, t = r.right - r.left, r.bottom - r.top
    f = str(OUT / (name + ".jpg"))
    o = subprocess.run(["powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Drawing;"
        f"$i=New-Object Drawing.Bitmap {w},{t};[Drawing.Graphics]::FromImage($i).CopyFromScreen({r.left},{r.top},0,0,$i.Size);"
        f"$i.Save('{f}',[Drawing.Imaging.ImageFormat]::Jpeg);[Convert]::ToBase64String([IO.File]::ReadAllBytes('{f}'))"],
        capture_output=True, text=True)
    print(f"IMG {name} {o.stdout.strip()}")


def boxes(h):
    """Cases de la page des choix (style « case automatique »)."""
    return [c for c in children(h) if cls(c) == "Button" and u.GetWindowLongW(c, -16) & 0xF == 3 and
            ("Quad9" in text(c) or "Google" in text(c))]


def start(lang):
    p = subprocess.Popen([SETUP])
    d = until(lambda: dialogs(p.pid))[0]
    combo = next(c for c in children(d) if cls(c) == "ComboBox")
    if u.SendMessageW(combo, 0x014D, ctypes.c_size_t(-1).value, ctypes.create_unicode_buffer(lang)) < 0:  # CB_SELECTSTRING
        raise SystemExit(f"language not offered: {lang}")
    press(d)
    main = until(lambda: next((h for h in dialogs(p.pid) if u.GetDlgItem(h, 1) and h != d), None))
    time.sleep(0.5)
    shot(main, f"welcome-{LANGS.index(lang):02}")
    press(main)  # Bienvenue
    until(lambda: any(cls(c).startswith("RichEdit") for c in children(main)))
    return p, main


def install(lang, tick, name):
    """Installe ; `tick` : état voulu des deux cases. Renvoie False si la page des choix a été sautée."""
    p, main = start(lang)
    press(main)
    time.sleep(1)
    b = boxes(main)
    if b:
        assert len(b) == 2, [text(x) for x in b]
        for x in b:
            assert u.SendMessageW(x, 0x00F0, 0, None) == 1, "box not ticked at first"
            if not tick:
                u.SendMessageW(x, 0x00F5, 0, None)  # BM_CLICK
            assert u.SendMessageW(x, 0x00F0, 0, None) == int(tick), "box did not change"
        time.sleep(0.5)
        shot(main, name)
        press(main)
        time.sleep(0.8)
    shot(main, name + "-components")
    press(main)
    time.sleep(0.8)
    shot(main, name + "-folder")
    press(main)  # Installer
    until(lambda: (APP / "Desinstaller.exe").exists(), 60, main)
    time.sleep(3)
    p.kill()  # dernière page : fermée sans lancer Lynxi
    return bool(b)


def choices():
    out = []
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Lynxi") as k:
        for v in ("SearchSuggestions", "SecureDns"):
            try:
                out.append(winreg.QueryValueEx(k, v)[0])
            except FileNotFoundError:
                out.append(None)
    return out


def secure_dns():
    """Lance le Lynxi installé : son moteur a-t-il reçu l'option DNS sécurisé ?"""
    subprocess.Popen([str(APP / "lynxi.exe")])

    def lines():
        o = subprocess.run(["powershell", "-NoProfile", "-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ForEach-Object CommandLine"], capture_output=True, text=True).stdout
        return o if "--no-pings" in o else None

    o = until(lines, 60)
    kill()
    return "DnsOverHttps" in o


def kill():
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    subprocess.run("taskkill /F /IM Lynxi-Setup.exe /T", shell=True, capture_output=True)
    time.sleep(2)


def clean():
    kill()
    shutil.rmtree(DATA, ignore_errors=True)
    shutil.rmtree(APP, ignore_errors=True)
    try:
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\Lynxi")
    except FileNotFoundError:
        pass


bad = []


def check(what, got, want):
    print(("OK   " if got == want else "FAIL ") + f"{what}: {got}")
    if got != want:
        bad.append(what)


clean()
for lang in LANGS:
    p, main = start(lang)
    shot(main, f"policy-{LANGS.index(lang):02}")
    press(main)
    until(lambda: len(boxes(main)) == 2, 5)
    shot(main, f"choices-{LANGS.index(lang):02}")
    p.kill()
    kill()

clean()
check("page shown on a new PC", install("English", True, "ticked"), True)
check("registry, both ticked", choices(), [1, 1])
check("secure DNS on when ticked", secure_dns(), True)

clean()
check("page shown on a new PC", install("English", False, "unticked"), True)
check("registry, both unticked", choices(), [0, 0])
check("secure DNS off when unticked", secure_dns(), False)

# Mise à jour silencieuse, comme celle que Lynxi lance.
subprocess.run([SETUP, "/S"], check=True)
time.sleep(5)
kill()
check("registry after a silent update", choices(), [0, 0])
check("secure DNS still off after a silent update", secure_dns(), False)

# Lynxi déjà réglé sur ce PC : la page est sautée et les réglages enregistrés gagnent.
(DATA / "profil").mkdir(parents=True, exist_ok=True)
(DATA / "profil" / "settings.json").write_text('{"doh":"mullvad","welcomed":true}')
check("page skipped when Lynxi already has settings", install("English", True, "again"), False)
check("saved settings win over the installer's choices", secure_dns(), True)
kill()
sys.exit(1 if bad else 0)
