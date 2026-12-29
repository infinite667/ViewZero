// The Download button below a video on YouTube, with its menu. A press only tells ViewZero what to save. Which
// video it is, ViewZero reads from the address itself.
(() => {
  if (window.top !== window || document.documentElement.dataset.viewzeroSave) return;
  document.documentElement.dataset.viewzeroSave = "1";
  const make = (tag, name, text, into) => {
    const e = document.createElement(tag);
    if (name) e.className = name;
    if (text) e.textContent = text;
    into?.append(e);
    return e;
  };
  const icon = into => {
    const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), p = document.createElementNS(ns, "path");
    s.setAttribute("viewBox", "0 0 24 24");
    p.setAttribute("d", "M12 4v11m-5-5 5 5 5-5M5 20h14");
    s.append(p);
    into.append(s);
  };
  // Closed boxes of their own, so the styles of YouTube and these never touch each other.
  const box = (tag, css) => {
    const host = document.createElement(tag), root = host.attachShadow({ mode: "closed" }), sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    root.adoptedStyleSheets = [sheet];
    return [host, root];
  };
  const FONT = "font-family:Roboto,Arial,sans-serif;";
  const [host, root] = box("viewzero-save", `
    :host{display:inline-flex;flex:none;margin-left:8px;vertical-align:middle}
    button{${FONT}display:flex;align-items:center;gap:6px;height:36px;padding:0 16px 0 12px;border:0;border-radius:18px;font-size:14px;font-weight:500;cursor:pointer;color:#fff;background:#7c4dff;white-space:nowrap}
    button:hover{background:#8f66ff} button:focus-visible{outline:2px solid #b79cff;outline-offset:2px}
    svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}`);
  const [menu, inside] = box("viewzero-menu", `
    :host{position:fixed;z-index:2147483000;width:320px;display:none} :host(.open){display:block}
    *{box-sizing:border-box}
    .card{${FONT}max-height:inherit;display:flex;flex-direction:column;padding:12px;border-radius:14px;background:#17151f;color:#f3effc;border:1px solid #37314a;box-shadow:0 12px 36px #0009;font-size:14px}
    .sides{flex:none;display:flex;padding:3px;border-radius:10px;background:#0f0e15;margin-bottom:8px}
    .sides button{flex:1;height:32px;border:0;border-radius:8px;background:none;color:#b9b2cc;font:inherit;font-weight:600;cursor:pointer}
    .sides button.on{background:#7c4dff;color:#fff}
    .list{overflow-y:auto;min-height:60px;max-height:236px;scrollbar-width:thin;scrollbar-color:#4a4260 transparent}
    .row{display:flex;align-items:center;width:100%;height:36px;padding:0 10px;border:0;border-radius:8px;background:none;color:inherit;font:inherit;cursor:pointer;text-align:left}
    .row:hover{background:#231f30} .row.on{background:#2d2545;color:#fff;box-shadow:inset 3px 0 #9b75ff}
    .row b{font-weight:600} .row i{font-style:normal;color:#b79cff;font-size:12px;margin-left:8px} .row span{margin-left:auto;color:#a59db9;font-size:12px}
    .note{flex:none;color:#a59db9;font-size:12px;line-height:1.4;padding:8px 4px 0}
    .go{flex:none;display:flex;gap:8px;margin-top:10px}
    .go button{flex:1;height:38px;border:0;border-radius:10px;background:#7c4dff;color:#fff;font:inherit;font-weight:600;cursor:pointer}
    .go button:hover{background:#8f66ff} .go button+button{background:#2d2840} .go button+button:hover{background:#3a3354}
    button:focus-visible{outline:2px solid #b79cff;outline-offset:1px}`);
  const card = make("div", "card", "", inside);
  const button = make("button", "", "", root);
  button.type = "button";
  button.title = "Save this video or its sound with ViewZero";
  icon(button);
  button.append("Download");

  const mb = n => n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : "1 MB";
  const SOUND = [[320, "Highest"], [256, ""], [192, ""], [128, "Smallest"]];
  let side = "mp4", chosen = { mp4: 0, mp3: 320 };
  const playing = () => {
    const id = new URLSearchParams(location.search).get("v"), of = r => r?.videoDetails?.videoId == id ? r : null;
    let now;
    try { now = document.getElementById("movie_player")?.getPlayerResponse?.(); } catch {}
    return of(now) || of(window.ytInitialPlayerResponse);
  };
  // What the video has, best first. A film in a wide shape has fewer lines than its name says, so both are kept.
  const qualities = r => {
    const all = r?.streamingData?.adaptiveFormats || [], found = new Map();
    const sound = Math.max(0, ...all.filter(f => /^audio\/mp4/.test(f.mimeType) && !(f.audioChannels > 2)).map(f => +f.contentLength || 0));
    for (const f of all) {
      const lines = Math.min(f.width || 0, f.height || 0), name = parseInt(f.qualityLabel);
      if (!/^video\//.test(f.mimeType) || !lines || !name) continue;
      // The one that will be saved: H.264 where there is one, and then AV1.
      const rank = (/avc1/.test(f.mimeType) ? 2 : /av01/.test(f.mimeType) ? 1 : 0) + (f.fps || 0) * 4;
      const old = found.get(name);
      if (!old || rank > old.rank) found.set(name, { name, lines, fps: f.fps || 0, rank, size: (+f.contentLength || 0) + sound });
    }
    return [...found.values()].sort((a, b) => b.name - a.name);
  };
  const list = () => {
    const id = new URLSearchParams(location.search).get("list") || "";
    // Those two are only for the person who signed in, and ViewZero does not hand the sign-in to the tool.
    return /^[\w-]{2,64}$/.test(id) && id != "WL" && id != "LL";
  };
  const close = () => menu.classList.remove("open");
  const send = whole => {
    const best = chosen[side];
    close();
    location.href = `viewzero-save:${side}/${best}/${whole ? "all" : "one"}`;
  };
  const draw = () => {
    card.replaceChildren();
    const r = playing(), sides = make("div", "sides", "", card);
    for (const [key, text] of [["mp4", "MP4 video"], ["mp3", "MP3 music"]]) {
      const b = make("button", side == key ? "on" : "", text, sides);
      b.onclick = () => { side = key; draw(); };
    }
    const rows = make("div", "list", "", card);
    const seconds = +r?.videoDetails?.lengthSeconds || 0;
    const all = side == "mp4"
      ? qualities(r).map((q, i) => ({ value: q.lines, name: q.name + "p", more: [q.fps > 30 ? q.fps + " fps" : "", q.name >= 4320 ? "8K" : q.name >= 2160 ? "4K" : i ? "" : "Highest"].filter(Boolean).join(" · "), size: q.size }))
      : SOUND.map(([n, more]) => ({ value: n, name: n + " kbps", more, size: n * 125 * seconds }));
    if (!all.some(q => q.value == chosen[side])) chosen[side] = all[0]?.value || 1080;
    for (const q of all) {
      const b = make("button", "row" + (q.value == chosen[side] ? " on" : ""), "", rows);
      make("b", "", q.name, b);
      if (q.more) make("i", "", q.more, b);
      if (q.size) make("span", "", mb(q.size), b);
      b.onclick = () => { chosen[side] = q.value; const at = rows.scrollTop; draw(); card.querySelector(".list").scrollTop = at; };
    }
    if (!all.length) make("div", "note", "The qualities are not known yet. ViewZero takes the best one up to 1080p.", rows);
    if (side == "mp3") make("div", "note", "YouTube's own sound has up to about 160 kbps. A higher number keeps it as it is, but cannot improve it.", card);
    const go = make("div", "go", "", card), whole = list();
    make("button", "", whole ? "This video" : "Download", go).onclick = e => e.isTrusted && send(false);
    if (whole) make("button", "", "Whole playlist", go).onclick = e => e.isTrusted && send(true);
  };
  const place = () => {
    const r = button.getBoundingClientRect(), below = innerHeight - r.bottom - 16, above = r.top - 72;
    const up = below < 300 && above > below;
    menu.style.maxHeight = Math.max(200, up ? above : below) + "px";
    menu.style.left = Math.max(8, Math.min(r.left, innerWidth - 336)) + "px";
    menu.style.top = up ? "auto" : r.bottom + 8 + "px";
    menu.style.bottom = up ? innerHeight - r.top + 8 + "px" : "auto";
  };
  button.onclick = () => {
    if (menu.classList.contains("open")) return close();
    document.body.append(menu);
    draw();
    place();
    menu.classList.add("open");
  };
  addEventListener("pointerdown", e => { const p = e.composedPath(); if (!p.includes(menu) && !p.includes(host)) close(); }, true);
  addEventListener("keydown", e => { if (e.key == "Escape") close(); }, true);
  addEventListener("scroll", e => { if (menu.classList.contains("open") && e.target == document) place(); }, true);
  addEventListener("resize", close);
  addEventListener("yt-navigate-start", close);

  // YouTube builds the row of buttons late, and makes it new for the next video.
  const settle = () => {
    const live = location.pathname != "/watch" || playing()?.videoDetails?.isLive;
    const row = live ? null : document.querySelector("ytd-watch-metadata #actions-inner #menu #top-level-buttons-computed") || document.querySelector("ytd-watch-metadata #actions-inner");
    if (!row) return host.remove();
    if (host.parentNode != row) row.append(host);
  };
  setInterval(() => document.hidden || settle(), 1000);
  addEventListener("yt-navigate-finish", settle);
  settle();
})();
