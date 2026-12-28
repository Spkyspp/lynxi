"""Mesure ce que coûte une page lourde (YouTube, TikTok, fil d'essai) dans le vrai Lynxi, sous Windows (GitHub Actions),
face à Edge et à Lynxi privé d'une de ses parties : temps d'affichage, processeur, mémoire, fluidité.

    python tools/ci/perf.py lynxi.exe résultat.json <local | general | onglets | adresse> [cas,cas…] [tours]

lynxi.exe doit être compilé avec CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true : la version publiée ignore LYNXI_DEBUG_PORT.
Ne pas lancer sur ton PC : le profil Lynxi est effacé (refusé hors de GitHub Actions)."""
import base64, http.server, json, os, pathlib, shutil, statistics, subprocess, sys, threading, time, urllib.request
import psutil, websocket

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Seulement dans GitHub Actions : ce script efface le profil de Lynxi.")

EXE, OUT, URL = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3]
DATA = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Lynxi"
EDGE_DATA = pathlib.Path(os.environ["RUNNER_TEMP"]) / "edge-perf"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
DEBUG = 9444
SETTLE, SCROLL = 12, 8  # secondes : chargement, puis défilement
sys.stdout.reconfigure(encoding="utf-8")

# Cas : (réglages de Lynxi, parties coupées). « edge » : Edge lui-même, profil neuf.
CASES = {
    "edge": None,
    "lynxi": ({}, ""),
    "nu": ({}, "scripts,requests,options,youtube"),  # la fenêtre de Lynxi autour d'un WebView2 sans rien de plus
    "sans-scripts": ({}, "scripts,youtube"),
    "sans-requetes": ({}, "requests"),
    "sans-options": ({}, "options"),
    "sans-bloqueur": ({"adblock": False}, ""),
    "sans-bandeaux": ({"cookie_banners": False}, ""),
    "sans-eco": ({"eco": False}, ""),
    "sans-doh": ({"doh": "off"}, ""),
    "veille-1min": ({"sleep_minutes": 1}, ""),
    # Options du moteur à l'essai (« ! » : retire une option que Lynxi met).
    "avant": ({"sleep_minutes": 10, "adjusted": 1}, "", "!--js-flags"),  # Lynxi 0.21.1
    "js-leger": ({}, "", "--js-flags=--optimize-for-size"),
    "js-2": ({}, "", "--js-flags=--max-semi-space-size=2"),
    "js-4": ({}, "", "--js-flags=--max-semi-space-size=4"),
    "js-8": ({}, "", "--js-flags=--max-semi-space-size=8"),
    "o-reseau": ({}, "", "!--disable-background-networking !--metrics-recording-only !--disable-breakpad !--disable-domain-reliability !--disable-sync"),
    "o-video": ({}, "", "!--autoplay-policy"),
    "o-son": ({}, "", "!AudioServiceOutOfProcess"),
    "o-cookies": ({}, "", "!--test-third-party-cookie-phaseout !ThirdPartyStoragePartitioning"),
    "o-fonctions": ({}, "", "!SpareRendererForSitePerProcess !OptimizationHints !MediaRouter !InterestFeedContentSuggestions"),
    "o-divers": ({}, "", "!--no-pings !Translate !msEdgeTranslate !--process-per-site !--renderer-process-limit"),
    "o-moitie": ({}, "", "!--autoplay-policy !AudioServiceOutOfProcess !--test-third-party-cookie-phaseout !ThirdPartyStoragePartitioning"),
    "o-ip": ({}, "", "!--force-webrtc-ip-handling-policy !DnsOverHttps:Fallback/true/Templates/https%3A%2F%2Fdns.quad9.net%2Fdns-query"),
}

# Fil d'essai, toujours le même : 30 vagues de cartes ajoutées comme sur YouTube, avec images, boutons et requêtes.
FEED = """<!DOCTYPE html><meta charset=utf-8><title>Fil</title><style>body{margin:0;font:14px sans-serif}#f{display:grid;grid-template-columns:repeat(4,1fr);gap:12px}
.card{height:220px;background:#eee;overflow:hidden}.card img{width:100%;height:140px}</style><div id=f></div><script>
let n=0;const f=document.getElementById("f");const add=()=>{let h="";for(let i=0;i<24;i++,n++){let deep="";
for(let k=0;k<14;k++)deep+=`<div class="yt-${k} c${n%700}-${k} style-scope" id="i${n}-${k}"><span class="t${k}"></span>`;deep+="</div>".repeat(14);
h+=`<div class=card><a href="/w?v=${n}"><img src="/img?${n}"></a><button class=menu>Menu ${n}</button><button>Regarder ${n}</button>${deep}</div>`}
f.insertAdjacentHTML("beforeend",h);for(let i=0;i<8;i++)fetch("/api?"+n+"-"+i,{method:"POST",body:"x"})};
add();let w=0;const t=setInterval(()=>{add();if(++w==30)clearInterval(t)},300)</script>"""
# Sites ouverts pendant l'essai des onglets.
TABS = ["https://www.roblox.com/games/920587237/Adopt-Me", "https://github.com/spkyspp/lynxi", "https://www.youtube.com/watch?v=aqz-KE-bpKQ"]
VISITS = ["https://fr.wikipedia.org/wiki/Lynx", "https://www.lemonde.fr/", "https://www.bbc.com/news", "https://stackoverflow.com/questions"]
hits = {}  # adresse demandée au serveur : heure de la première demande
PIXEL = base64.b64decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7")

# Posé avant la page : tâches longues, images affichées par seconde.
WATCH = """(()=>{const p=window.__perf={long:0,blocked:0,lcp:0};try{
new PerformanceObserver(l=>{for(const e of l.getEntries()){p.long++;p.blocked+=e.duration-50}}).observe({type:"longtask",buffered:true});
new PerformanceObserver(l=>{for(const e of l.getEntries())p.lcp=e.startTime}).observe({type:"largest-contentful-paint",buffered:true})}catch(e){}})()"""
READ = """(()=>{const n=performance.getEntriesByType("navigation")[0]||{},q=[...document.querySelectorAll("video")].sort((a,b)=>b.currentTime-a.currentTime)[0];
const r=q&&q.getVideoPlaybackQuality();return JSON.stringify({url:location.href,title:document.title,ttfb:n.responseStart,dcl:n.domContentLoadedEventEnd,load:n.loadEventEnd,
fcp:(performance.getEntriesByName("first-contentful-paint")[0]||{}).startTime,...window.__perf,nodes:document.querySelectorAll("*").length,
video:q?{t:q.currentTime,w:q.videoWidth,h:q.videoHeight,paused:q.paused,total:r.totalVideoFrames,dropped:r.droppedVideoFrames}:null})})()"""
FRAMES = """new Promise(done=>{const t=[],end=performance.now()+%d;let y=0;const e=document.scrollingElement;const step=n=>{t.push(n);
window.scrollBy(0,40);n<end?requestAnimationFrame(step):done(JSON.stringify({fps:1000*(t.length-1)/(t.at(-1)-t[0]),slow:t.slice(1).filter((x,i)=>x-t[i]>50).length,y:e.scrollTop}))};
requestAnimationFrame(step)})"""


class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        hits.setdefault(self.path, time.time())
        path = self.path.split("?")[0]
        body, kind = {"/feed": (FEED.encode(), "text/html"), "/img": (PIXEL, "image/gif")}.get(path, (b"<title>pret</title>", "text/html"))
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.do_GET()

    def log_message(self, *a):
        pass


class Page:
    """Une page, pilotée par le protocole de débogage."""

    def __init__(self, url):
        self.ws = websocket.create_connection(url, timeout=60, suppress_origin=True)
        self.n, self.bytes, self.requests = 0, 0, 0

    def send(self, method, **params):
        self.n += 1
        self.ws.send(json.dumps({"id": self.n, "method": method, "params": params}))
        return self.pump(until=self.n)

    def pump(self, until=None, seconds=60):
        """Lit les messages : jusqu'à la réponse `until`, ou pendant `seconds`."""
        end = time.time() + seconds
        while time.time() < end:
            self.ws.settimeout(max(0.05, end - time.time()))
            try:
                m = json.loads(self.ws.recv())
            except websocket.WebSocketTimeoutException:
                break
            if m.get("method") == "Network.requestWillBeSent":
                self.requests += 1
            elif m.get("method") == "Network.loadingFinished":
                self.bytes += m["params"]["encodedDataLength"]
            if until and m.get("id") == until:
                if "error" in m:
                    raise RuntimeError(m["error"])
                return m["result"]
        if until:
            raise RuntimeError("no answer")

    def js(self, code):
        r = self.send("Runtime.evaluate", expression=code, awaitPromise=True, returnByValue=True, userGesture=True)["result"].get("value")
        return json.loads(r) if isinstance(r, str) else r


def stop():
    for name in ("lynxi.exe", "msedge.exe", "msedgewebview2.exe"):
        subprocess.run(f"taskkill /F /IM {name} /T", shell=True, capture_output=True)
    time.sleep(1.5)


def usage(edge):
    """{numéro: (rôle, secondes de processeur, Mo, Mo réservés)} de tout le navigateur. Réservés : même ce que Windows a sorti de la mémoire vive."""
    out = {}
    for p in psutil.process_iter(["name", "cmdline"]):
        try:
            name, cmd = (p.info["name"] or "").lower(), " ".join(p.info["cmdline"] or [])
            if edge and not (name == "msedge.exe" and "edge-perf" in cmd) or not edge and not (name == "lynxi.exe" or name == "msedgewebview2.exe" and "Lynxi" in cmd):
                continue
            kind = cmd.split("--type=")[1].split()[0] if "--type=" in cmd else "main"
            if kind == "utility" and "--utility-sub-type=" in cmd:
                kind = cmd.split("--utility-sub-type=")[1].split()[0].split(".")[0]
            t = p.cpu_times()
            # « uss » : la mémoire que montre le Gestionnaire des tâches de Windows.
            m = p.memory_full_info()
            out[p.pid] = ("lynxi" if name == "lynxi.exe" else kind, t.user + t.system, m.uss / 1048576, m.private / 1048576)
        except psutil.Error:
            pass
    return out


def by_role(rows):
    total = {}
    for role, v in rows:
        total[role] = round(total.get(role, 0) + v, 2)
    return dict(sorted(total.items(), key=lambda x: -x[1]))


def spent(a, b):
    return by_role((role, t - (a[pid][1] if pid in a else 0)) for pid, (role, t, *_) in b.items())


def targets():
    return json.load(urllib.request.urlopen(f"http://127.0.0.1:{DEBUG}/json", timeout=3))


def start(case, keep=False):
    """Lance le navigateur sur une page vide, avec un profil neuf (ou celui du lancement précédent : `keep`)."""
    stop()
    hits.clear()
    blank, conf = f"http://localhost:{PORT}/", CASES[case]
    if conf is None:
        if not keep:
            shutil.rmtree(EDGE_DATA, ignore_errors=True)
        begin = time.time()
        subprocess.Popen([EDGE, f"--user-data-dir={EDGE_DATA}", f"--remote-debugging-port={DEBUG}", "--remote-allow-origins=*", "--no-first-run",
                          "--no-default-browser-check", "--window-size=1100,720", blank])
    else:
        # Tout est effacé, sauf les listes de filtres déjà prêtes.
        for d in DATA.iterdir() if DATA.exists() else []:
            if d.name != "filters" and not keep:
                shutil.rmtree(d, ignore_errors=True) if d.is_dir() else d.unlink(missing_ok=True)
        (DATA / "profil").mkdir(parents=True, exist_ok=True)
        (DATA / "profil" / "settings.json").write_text(json.dumps({"language": "fr", "welcomed": True, "default_prompt": False, "auto_update": False} | conf[0]))
        begin = time.time()
        subprocess.Popen([EXE, blank], env=os.environ | {"LYNXI_DEBUG_PORT": str(DEBUG), "LYNXI_OFF": conf[1], "LYNXI_DEBUG_ARGS": conf[2] if len(conf) > 2 else ""}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    end = time.time() + 40
    while time.time() < end:
        try:
            for t in targets():
                if t["type"] == "page" and t["url"] == blank and t["title"] == "pret":
                    time.sleep(4)  # démarrage fini : seule la page est mesurée
                    page = Page(t["webSocketDebuggerUrl"])
                    page.started = hits["/"] - begin
                    return page
        except OSError:
            pass
        time.sleep(0.3)
    raise RuntimeError(f"{case}: page not found")


def measure(case, shot=None):
    page, edge = start(case), CASES[case] is None
    try:
        page.send("Performance.enable")
        page.send("Network.enable", maxTotalBufferSize=0, maxResourceBufferSize=0)
        page.send("Page.enable")
        page.send("Page.addScriptToEvaluateOnNewDocument", source=WATCH)
        a = usage(edge)
        page.send("Page.navigate", url=TARGET)
        page.pump(seconds=SETTLE)
        b, info = usage(edge), page.js(READ)
        metrics = {m["name"]: m["value"] for m in page.send("Performance.getMetrics")["metrics"]}
        if shot:
            img = page.send("Page.captureScreenshot", format="jpeg", quality=40)["data"]
            print(f"image {case} data:image/jpeg;base64,{img}")
        c = usage(edge)
        scroll = page.js(FRAMES % (SCROLL * 1000))
        d = usage(edge)
        end = page.js(READ)
    finally:
        page.ws.close()
    return {"info": info, "end": end, "requests": page.requests, "MB": round(page.bytes / 1048576, 2), "scroll": scroll,
            "cpu_load": spent(a, b), "cpu_scroll": spent(c, d), "mem": mem(d), "commit": commit(d),
            "js": {k: round(metrics[k], 2) for k in ("ScriptDuration", "LayoutDuration", "RecalcStyleDuration", "TaskDuration")}, "heap": round(metrics["JSHeapUsedSize"] / 1048576)}


def opens(edge, url):
    """Un lien ouvert depuis un autre programme : le navigateur déjà lancé l'ouvre dans un onglet."""
    subprocess.Popen([EDGE, f"--user-data-dir={EDGE_DATA}", url] if edge else [EXE, url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def mem(u):
    return by_role((p[0], p[2]) for p in u.values())


def commit(u):
    return round(sum(p[3] for p in u.values()))


def general(case):
    """Démarrage (profil neuf, puis profil déjà utilisé), repos, ouverture d'un onglet vide."""
    edge = CASES[case] is None
    page = start(case)
    first = page.started
    page.ws.close()
    time.sleep(3)
    page = start(case, keep=True)
    page.ws.close()
    time.sleep(10)
    a = usage(edge)
    time.sleep(10)
    b, opened = usage(edge), []
    for i in range(4):
        begin = time.time()
        opens(edge, f"http://localhost:{PORT}/tab?{i}")
        while f"/tab?{i}" not in hits and time.time() < begin + 10:
            time.sleep(0.005)
        opened.append(hits.get(f"/tab?{i}", begin + 10) - begin)
        time.sleep(1.5)
    return {"first": first, "again": page.started, "idle": mem(b), "cpu": spent(a, b), "processes": len(b), "tab": statistics.median(opened),
            "each": sorted(((p[0], round(p[2])) for p in b.values()), key=lambda x: -x[1])}


def tabs(case):
    """Mémoire de trois onglets (Roblox, GitHub, YouTube devant), deux minutes plus tard, puis après d'autres pages dans le même onglet."""
    edge = CASES[case] is None
    start(case).ws.close()
    for url in TABS:
        opens(edge, url)
        time.sleep(8)
    time.sleep(12)
    a = usage(edge)
    time.sleep(110)
    b = usage(edge)
    front = next(t for t in targets() if t["type"] == "page" and "youtube.com" in t["url"])
    page = Page(front["webSocketDebuggerUrl"])
    for url in VISITS:
        page.send("Page.navigate", url=url)
        page.pump(seconds=8)
    page.ws.close()
    c = usage(edge)
    return {"now": mem(a), "later": mem(b), "visits": mem(c), "commit": commit(a), "commit_later": commit(b), "processes": len(a), "cpu": spent(a, b),
            "each": sorted(((p[0], round(p[2])) for p in a.values()), key=lambda x: -x[1]), "open": sorted((t["type"], t["url"][:60]) for t in targets())}


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
PORT = server.server_address[1]
threading.Thread(target=server.serve_forever, daemon=True).start()
TARGET = f"http://localhost:{PORT}/feed" if URL == "local" else URL
cases = sys.argv[4].split(",") if len(sys.argv) > 4 and sys.argv[4] else list(CASES)
rounds = int(sys.argv[5]) if len(sys.argv) > 5 else 3

# Premier démarrage : les listes de filtres sont téléchargées et préparées une fois pour toutes.
start("lynxi").ws.close()
end = time.time() + 90
while not (DATA / "filters" / "engine.dat").exists() and time.time() < end:
    time.sleep(1)
print("filters ready:", (DATA / "filters" / "engine.dat").exists(), flush=True)

results = {c: [] for c in cases}
for turn in range(rounds):
    # L'ordre change à chaque tour : le premier ne profite pas toujours du même réseau ou d'une machine reposée.
    for case in cases[turn % len(cases):] + cases[:turn % len(cases)]:
        try:
            r = general(case) if URL == "general" else tabs(case) if URL == "onglets" else measure(case, shot=turn == 0 and case in ("edge", "lynxi"))
            results[case].append(r)
            print(turn, case, json.dumps(r, ensure_ascii=False), flush=True)
        except Exception as e:
            print(turn, case, "FAILED", repr(e), flush=True)
stop()
OUT.write_text(json.dumps(results, ensure_ascii=False, indent=1), encoding="utf-8")

COLUMNS = {
    "affichage s": lambda r: (r["info"].get("fcp") or 0) / 1000, "grande image s": lambda r: (r["info"].get("lcp") or 0) / 1000,
    "proc. chargement s": lambda r: sum(r["cpu_load"].values()), "dont page s": lambda r: r["cpu_load"].get("renderer", 0),
    "dont moteur s": lambda r: r["cpu_load"].get("main", 0), "dont lynxi.exe s": lambda r: r["cpu_load"].get("lynxi", 0),
    "blocages ms": lambda r: r["info"].get("blocked") or 0, "script s": lambda r: r["js"]["ScriptDuration"], "mise en page s": lambda r: r["js"]["LayoutDuration"] + r["js"]["RecalcStyleDuration"],
    "proc. défilement s": lambda r: sum(r["cpu_scroll"].values()), "images/s": lambda r: r["scroll"]["fps"],
    "mémoire Mo": lambda r: sum(r["mem"].values()), "requêtes": lambda r: r["requests"], "Mo reçus": lambda r: r["MB"],
}
if URL == "general":
    COLUMNS = {
        "1er démarrage s": lambda r: r["first"], "démarrage s": lambda r: r["again"], "nouvel onglet s": lambda r: r["tab"],
        "repos Mo": lambda r: sum(r["idle"].values()), "dont lynxi.exe Mo": lambda r: r["idle"].get("lynxi", 0), "processus": lambda r: r["processes"],
        "proc. au repos (10 s)": lambda r: sum(r["cpu"].values()),
    }
elif URL == "onglets":
    COLUMNS = {
        "3 onglets Mo": lambda r: sum(r["now"].values()), "dont pages Mo": lambda r: r["now"].get("renderer", 0), "dont graphismes Mo": lambda r: r["now"].get("gpu-process", 0),
        "dont moteur Mo": lambda r: r["now"].get("main", 0), "dont lynxi.exe Mo": lambda r: r["now"].get("lynxi", 0), "processus": lambda r: r["processes"],
        "réservés Mo": lambda r: r["commit"], "2 min après Mo": lambda r: sum(r["later"].values()), "réservés 2 min après Mo": lambda r: r["commit_later"], "après 4 autres pages Mo": lambda r: sum(r["visits"].values()), "proc. en 2 min s": lambda r: sum(r["cpu"].values()),
    }
lines = [f"### {URL} (médiane de {rounds})", "| cas | " + " | ".join(COLUMNS) + " |", "|---" * (len(COLUMNS) + 1) + "|"]
for case, rs in results.items():
    if rs:
        lines.append(f"| {case} | " + " | ".join(f"{statistics.median(f(r) for r in rs):.4g}" for f in COLUMNS.values()) + " |")
table = "\n".join(lines)
print(table)
with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
    f.write(table + "\n\n")
