// Mode lecture de Lynxi : affiche l'article de la page sans pubs ni menus.
// Utilise Readability (Mozilla, licence Apache 2.0), chargé juste avant ce script.
(function (opts) {
  const old = document.getElementById("__lynxi_reader");
  if (old && opts.speak) { old.__speak(); return "open"; }
  if (old && opts.auto) return "open";
  if (old) { old.__close(); return "closed"; }
  let article;
  try { article = new Readability(document.cloneNode(true)).parse(); } catch (e) { article = null; }
  if (!article || !article.content || (article.textContent || "").trim().length < 200) return opts.auto ? "none-auto" : "none";

  const host = document.createElement("div");
  host.id = "__lynxi_reader";
  const root = host.attachShadow({ mode: "open" });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    :host { all: initial; }
    .wrap { position: fixed; inset: 0; z-index: 2147483647; overflow: auto; font-family: Georgia, "Iowan Old Style", "Times New Roman", serif; }
    .wrap.light { background: #fbfaf7; color: #1d1d1b; } .wrap.sepia { background: #f4ecd8; color: #3b2f1e; } .wrap.dark { background: #1f1f1d; color: #e8e6e0; }
    .bar { position: sticky; top: 0; display: flex; align-items: center; gap: 8px; padding: 10px 18px; font: 13px system-ui, "Segoe UI", sans-serif; backdrop-filter: blur(8px); }
    .light .bar { background: #fbfaf7e6; } .sepia .bar { background: #f4ecd8e6; } .dark .bar { background: #1f1f1de6; }
    .bar .site { flex: 1; opacity: .65; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .bar button { font: inherit; color: inherit; background: rgba(127,127,127,.15); border: 0; border-radius: 6px; padding: 6px 10px; cursor: pointer; }
    .bar button:hover { background: rgba(127,127,127,.3); }
    .bar .sw { width: 26px; height: 26px; padding: 0; border-radius: 50%; border: 2px solid rgba(127,127,127,.4); }
    .bar .sw.on { border-color: ${opts.accent}; }
    article { max-width: 42em; margin: 0 auto; padding: 24px 24px 120px; line-height: 1.7; }
    h1.title { font-size: 2em; line-height: 1.25; margin: 0 0 8px; }
    .by { opacity: .65; font: 14px system-ui, "Segoe UI", sans-serif; margin-bottom: 28px; }
    article img, article video, article figure { max-width: 100%; height: auto; }
    article a { color: ${opts.accent}; }
    article pre, article code { font-family: Consolas, ui-monospace, monospace; font-size: .9em; }
    article pre { overflow: auto; padding: 12px; background: rgba(127,127,127,.12); border-radius: 6px; }
    article blockquote { margin: 1em 0; padding-left: 1em; border-left: 3px solid rgba(127,127,127,.4); opacity: .9; }
    article table { border-collapse: collapse; } article td, article th { border: 1px solid rgba(127,127,127,.3); padding: 4px 8px; }
    article .spk { background: rgba(127,127,127,.18); border-radius: 4px; box-shadow: 0 0 0 4px rgba(127,127,127,.18); }
  `);
  root.adoptedStyleSheets = [sheet];

  const wrap = document.createElement("div");
  let theme = opts.theme, size = opts.size;
  wrap.className = "wrap " + theme;
  const bar = document.createElement("div"); bar.className = "bar";
  const site = document.createElement("span"); site.className = "site"; site.textContent = article.siteName || location.hostname;
  const mk = (label, title, fn, cls) => { const b = document.createElement("button"); b.textContent = label; b.title = title; if (cls) b.className = cls; b.onclick = fn; return b; };
  const art = document.createElement("article");
  const apply = () => { art.style.fontSize = size + "px"; wrap.className = "wrap " + theme; sws.forEach(s => s.classList.toggle("on", s.dataset.t === theme)); window.ipc && window.ipc.postMessage("key:readerprefs:" + theme + ":" + size); };
  const sws = [["light", "#fbfaf7"], ["sepia", "#f4ecd8"], ["dark", "#1f1f1d"]].map(([t, c]) => { const b = mk("", opts.labels[t], () => { theme = t; apply(); }, "sw"); b.dataset.t = t; b.style.background = c; return b; });
  // Lecture à voix haute : paragraphe par paragraphe (les longs textes sont coupés par le moteur vocal),
  // avec le paragraphe lu surligné. Voix de Windows, rien n'est envoyé sur Internet.
  let speaking = false;
  const spk = mk("🔊", opts.labels.speak, () => speak());
  const stopSpeak = () => {
    speaking = false; spk.textContent = "🔊"; spk.title = opts.labels.speak;
    if (window.speechSynthesis) speechSynthesis.cancel();
    art.querySelectorAll(".spk").forEach(e => e.classList.remove("spk"));
  };
  function speak() {
    if (!window.speechSynthesis) return;
    if (speaking) return stopSpeak();
    speaking = true; spk.textContent = "⏹"; spk.title = opts.labels.stop;
    const list = [h1, ...body.querySelectorAll("p,h2,h3,h4,li,blockquote,figcaption")].filter(e => e.textContent.trim().length > 1 && !e.querySelector("p,li"));
    const lang = document.documentElement.lang || "";
    let i = 0;
    const next = () => {
      if (!speaking) return;
      list.forEach(e => e.classList.remove("spk"));
      if (i >= list.length) return stopSpeak();
      const el = list[i++]; el.classList.add("spk");
      el.scrollIntoView({ block: "center", behavior: "smooth" });
      const u = new SpeechSynthesisUtterance(el.textContent.trim().slice(0, 4000));
      if (lang) u.lang = lang;
      u.onend = next; u.onerror = () => { if (speaking) next(); };
      speechSynthesis.speak(u);
    };
    speechSynthesis.cancel();
    next();
  }
  host.__speak = speak;
  bar.append(site, spk, mk("A−", opts.labels.smaller, () => { size = Math.max(14, size - 2); apply(); }), mk("A+", opts.labels.bigger, () => { size = Math.min(32, size + 2); apply(); }), ...sws, mk("✕", opts.labels.close, () => close()));

  const h1 = document.createElement("h1"); h1.className = "title"; h1.textContent = article.title || document.title;
  const by = document.createElement("div"); by.className = "by";
  const minutes = Math.max(1, Math.round((article.textContent || "").split(/\s+/).length / 230));
  by.textContent = [article.byline, opts.labels.minutes.replace("{0}", minutes)].filter(Boolean).join(" · ");
  const body = document.createElement("div");
  body.innerHTML = article.content;
  art.append(h1, by, body);
  wrap.append(bar, art);
  root.append(wrap);

  const prevOverflow = document.documentElement.style.overflow;
  const onKey = (e) => { if (e.key === "Escape") close(); };
  function close() { stopSpeak(); host.remove(); document.documentElement.style.overflow = prevOverflow; removeEventListener("keydown", onKey, true); }
  host.__close = close;
  addEventListener("keydown", onKey, true);
  document.documentElement.style.overflow = "hidden";
  document.documentElement.appendChild(host);
  apply();
  wrap.focus();
  if (opts.speak) speak();
  return "open";
})
