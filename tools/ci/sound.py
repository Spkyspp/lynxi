"""Joue un son dans une page du vrai Lynxi, sous Windows (GitHub Actions), et le capte comme le font Discord ou OBS quand
ils partagent sa fenêtre : par le processus de la fenêtre et ceux qu'il a lancés (« process loopback » de Windows).

    python tools/ci/sound.py lynxi.exe [ancien-lynxi.exe]

L'ancien Lynxi, s'il est donné, sert de comparaison : son résultat est affiché, sans faire échouer l'essai.
Ne pas lancer sur ton PC : le profil Lynxi est effacé (refusé hors de GitHub Actions)."""
import array, ctypes, http.server, json, os, pathlib, shutil, subprocess, sys, threading, time, uuid
from ctypes import wintypes

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface le profil de Lynxi.")

sys.stdout.reconfigure(encoding="utf-8")
hits, names = [], {}
PAGE = b"""<!DOCTYPE html><title>Son</title><h1>Son</h1><script>
const c=new AudioContext(),o=c.createOscillator(),g=c.createGain();g.gain.value=.3;o.connect(g).connect(c.destination);o.start();
addEventListener("click",()=>c.resume());setInterval(()=>fetch("/say?"+(c.state=="running"&&c.currentTime>1?"playing":c.state)),500)</script>"""


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.append(self.path)
        body = PAGE if self.path == "/" else b"ok"
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


# ----- Capture du son d'un processus et de ses enfants (ActivateAudioInterfaceAsync). -----
P, HR = ctypes.c_void_p, ctypes.HRESULT
guid = lambda s: (ctypes.c_ubyte * 16).from_buffer_copy(uuid.UUID(s).bytes_le)
IUNKNOWN, AGILE = guid("00000000-0000-0000-C000-000000000046"), guid("94EA2B94-E9CC-49E0-C0FF-EE64CA8F5B90")
HANDLER = guid("41D949AB-9862-444A-80F6-C261334DA5EB")
AUDIO_CLIENT, CAPTURE_CLIENT = guid("1CB9AD4C-DBFA-4C32-B178-C2F568A703B2"), guid("C8ADBD64-E71E-48A0-A4DE-185C395CD317")


class Params(ctypes.Structure):  # AUDIOCLIENT_ACTIVATION_PARAMS
    _fields_ = [("type", wintypes.DWORD), ("pid", wintypes.DWORD), ("mode", wintypes.DWORD)]


class Blob(ctypes.Structure):  # PROPVARIANT de type VT_BLOB
    _fields_ = [("vt", wintypes.WORD), ("reserved", wintypes.WORD * 3), ("size", wintypes.ULONG), ("data", P)]


class Format(ctypes.Structure):  # WAVEFORMATEX
    _pack_ = 1
    _fields_ = [("tag", wintypes.WORD), ("channels", wintypes.WORD), ("rate", wintypes.DWORD), ("bytes", wintypes.DWORD),
                ("align", wintypes.WORD), ("bits", wintypes.WORD), ("extra", wintypes.WORD)]


def call(obj, index, types, *args):
    """Appelle la méthode n° `index` d'un objet COM."""
    table = ctypes.cast(obj, ctypes.POINTER(ctypes.POINTER(P))).contents
    return ctypes.WINFUNCTYPE(HR, P, *types)(table[index])(obj, *args)


done = threading.Event()


@ctypes.WINFUNCTYPE(ctypes.c_long, P, P, ctypes.POINTER(P))
def query(this, iid, out):
    known = ctypes.string_at(iid, 16) in (bytes(IUNKNOWN), bytes(AGILE), bytes(HANDLER))
    out[0] = this if known else None
    return 0 if known else -2147467262  # E_NOINTERFACE


@ctypes.WINFUNCTYPE(wintypes.ULONG, P)
def count(this):
    return 1


@ctypes.WINFUNCTYPE(ctypes.c_long, P, P)
def completed(this, op):
    done.set()
    return 0


table = (P * 4)(*(ctypes.cast(f, P).value for f in (query, count, count, completed)))
handler = (P * 1)(ctypes.addressof(table))


def capture(pid, seconds=4):
    """Son le plus fort capté (0 : silence, 1 : maximum)."""
    params = Params(1, pid, 0)  # PROCESS_LOOPBACK, INCLUDE_TARGET_PROCESS_TREE
    blob, op, hr, client, reader = Blob(65, (0, 0, 0), ctypes.sizeof(params), ctypes.addressof(params)), P(), ctypes.c_long(), P(), P()
    done.clear()
    activate = ctypes.WinDLL("mmdevapi").ActivateAudioInterfaceAsync
    activate.argtypes, activate.restype = [wintypes.LPCWSTR, P, P, P, P], HR
    activate("VAD\\Process_Loopback", AUDIO_CLIENT, ctypes.byref(blob), handler, ctypes.byref(op))
    if not done.wait(10):
        raise RuntimeError("process loopback: no answer")
    call(op, 3, [P, P], ctypes.byref(hr), ctypes.byref(client))
    if hr.value:
        raise ctypes.WinError(hr.value)
    fmt = Format(1, 2, 44100, 44100 * 4, 4, 16, 0)
    call(client, 3, [ctypes.c_int, wintypes.DWORD, ctypes.c_longlong, ctypes.c_longlong, P, P], 0, 0x20000, 2_000_000, 0, ctypes.byref(fmt), None)
    call(client, 14, [P, P], CAPTURE_CLIENT, ctypes.byref(reader))
    call(client, 10, [])
    peak, end = 0, time.time() + seconds
    while time.time() < end:
        time.sleep(0.02)
        size = wintypes.UINT()
        call(reader, 5, [P], ctypes.byref(size))
        while size.value:
            data, frames, flags = P(), wintypes.UINT(), wintypes.DWORD()
            call(reader, 3, [P, P, P, P, P], ctypes.byref(data), ctypes.byref(frames), ctypes.byref(flags), None, None)
            if frames.value and not flags.value & 2:  # AUDCLNT_BUFFERFLAGS_SILENT
                peak = max(peak, max(map(abs, array.array("h", ctypes.string_at(data, frames.value * 4)))))
            call(reader, 4, [wintypes.UINT], frames.value)
            call(reader, 5, [P], ctypes.byref(size))
    call(client, 11, [])
    return peak / 32768


def wait(test, seconds):
    end = time.time() + seconds
    while time.time() < end:
        r = test()
        if r:
            return r
        time.sleep(0.2)


def click(pid):
    """Clique dans la page : le moteur ne joue pas de son avant."""
    u = ctypes.windll.user32

    def each(h, _):
        owner, r = wintypes.DWORD(), wintypes.RECT()
        u.GetWindowThreadProcessId(h, ctypes.byref(owner))
        u.GetWindowRect(h, ctypes.byref(r))
        if owner.value != pid or not u.IsWindowVisible(h) or r.right - r.left < 200 or r.bottom - r.top < 200:
            return True
        u.SetForegroundWindow(h)
        u.SetCursorPos((r.left + r.right) // 2, r.top + (r.bottom - r.top) * 3 // 4)
        time.sleep(0.2)
        u.mouse_event(2, 0, 0, 0, 0)
        time.sleep(0.05)
        u.mouse_event(4, 0, 0, 0, 0)
        return False

    u.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)(each), 0)


def engine():
    """Processus du moteur : [(numéro, parent, rôle)]."""
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process | "
        "ForEach-Object { \"$($_.ProcessId)|$($_.ParentProcessId)|$($_.Name)|$($_.CommandLine)\" }"], capture_output=True, text=True).stdout
    lines = [(line.split("|", 3) + [""] * 3)[:4] for line in out.splitlines()]
    names.update({pid: name for pid, _, name, _ in lines})
    found = []
    for pid, parent, name, cmd in lines:
        if name == "msedgewebview2.exe" and "Lynxi" in cmd:
            role = "audio" if "audio.mojom.AudioService" in cmd else cmd.split("--type=")[1].split()[0] if "--type=" in cmd else "main"
            found.append((int(pid), int(parent), role))
    return found


def stop():
    subprocess.run("taskkill /F /IM lynxi.exe /T", shell=True, capture_output=True)
    time.sleep(2)


def heard(exe, limited):
    """(son capté par la fenêtre de Lynxi, son capté directement chez le processus qui le joue)"""
    stop()
    data = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Lynxi"
    shutil.rmtree(data, ignore_errors=True)
    (data / "profil").mkdir(parents=True, exist_ok=True)
    (data / "profil" / "settings.json").write_text(json.dumps({"language": "fr", "welcomed": True, "default_prompt": False}))
    hits.clear()
    # Ces machines lancent tout en administrateur, et WebView2 est alors lancé par un autre programme que Lynxi.
    # `limited` : sans ces droits, comme sur un vrai PC.
    cmd = f'"{os.path.abspath(exe)}" http://localhost:{PORT}/'
    subprocess.Popen(["runas", "/trustlevel:0x20000", cmd] if limited else cmd)
    pid = wait(lambda: next((int(l.split('","')[1]) for l in subprocess.run('tasklist /FO CSV /NH /FI "IMAGENAME eq lynxi.exe"',
        shell=True, capture_output=True, text=True).stdout.splitlines() if l.startswith('"lynxi.exe"')), None), 20)
    if not pid:
        raise RuntimeError("Lynxi did not start")
    wait(lambda: any("/say" in h for h in hits), 40)
    for _ in range(5):
        time.sleep(1)
        click(pid)
        if wait(lambda: "/say?playing" in hits, 4):
            break
    else:
        raise RuntimeError(f"the page plays nothing (seen: {sorted(set(hits))})")
    tree = engine()
    parent = next(p for _, p, role in tree if role == "main")
    print(f"   limited={limited} lynxi.exe {pid}, engine started by {names.get(str(parent))} {parent}, engine (pid, parent, role): {tree}")
    player = next((p for p, _, role in tree if role == "audio"), None) or next(p for p, _, role in tree if role == "main")
    result = capture(pid), capture(player)
    stop()
    return result


ctypes.windll.shcore.SetProcessDpiAwareness(2)
ctypes.OleDLL("ole32").CoInitializeEx(None, 0)
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
PORT = server.server_address[1]
threading.Thread(target=server.serve_forever, daemon=True).start()

failed = 0
for name, exe in [("BEFORE", e) for e in sys.argv[2:]] + [("NOW", sys.argv[1])]:
    for limited in (True, False):
        try:
            window, player = heard(exe, limited)
            ok, text = window > 0.01, f"sound of the shared window: {window:.4f}, played by the engine: {player:.4f}"
        except Exception as e:
            ok, text = False, repr(e)
            stop()
        failed += name == "NOW" and limited and not ok
        print(f"{'OK     ' if ok else 'SILENT '} {name} limited={limited} {text}", flush=True)
sys.exit(1 if failed else 0)
