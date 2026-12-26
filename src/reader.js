// Reading mode, and the page side of translation. Runs in a world of its own inside the page,
// so the page cannot call it or change how it works. Text only ever goes back in as text.
var vzPage = (() => {
  const INLINE = "a,abbr,b,bdi,bdo,br,cite,code,del,dfn,em,font,i,img,ins,kbd,label,mark,q,s,samp,small,span,strong,sub,sup,time,u,var,wbr";
  // These stay as they are. In the middle of a sentence they keep their place.
  const FIXED = "br,canvas,code,iframe,img,input,kbd,math,meter,object,picture,pre,progress,samp,script,select,style,svg,template,textarea,noscript,var,video,audio,wbr,[translate=no],.notranslate,[contenteditable=''],[contenteditable=true]";
  const BLOCK = `:not(${INLINE},${FIXED},svg *,math *,picture *,select *,object *,video *,audio *)`;
  const fixed = e => e.matches(FIXED);
  const flows = e => fixed(e) || (e.matches(INLINE) && !e.querySelector(BLOCK));
  const letters = /\p{L}/u;
  const known = new Map(); // What was translated before, for text that comes back.
  let pair = ""; // The languages that this belongs to.
  let mine = new WeakMap(); // The text that was put into a node.
  let units = [], batch = [], shown = [], on = false, wake = null, timer = 0, watch = null, title = null;
  let view = null;

  // ---- What the page says and looks like
  const WORDS = {
    en: "the and of to is that with for was are this from", de: "der die und das ist nicht mit den ein von sich auch",
    fr: "le les des est une dans pour que qui pas sur avec", es: "el los las que una por con para del como pero está",
    pt: "que não uma os para com dos mais como são ao pelo", it: "il che di non per una sono della con gli anche più",
    nl: "het een van dat niet zijn op met voor ook aan wordt", sv: "och att det som är för på inte med av till den",
    da: "og at det er af til ikke på med som har blev", nb: "og det er som på til ikke av med har å ble",
    fi: "ja on ei että se oli hän mutta kun myös ovat tai", pl: "nie się jest na że do jak przez są dla oraz jego",
    cs: "je se na že to jako byl pro ale které podle jsou", sk: "je sa na že to ako bol pre ale ktoré podľa sú",
    hu: "az és hogy nem egy is volt meg csak ez mint még", ro: "și în de la nu este cu care pe din sunt mai",
    tr: "bir ve bu için ile olarak da daha çok olan sonra gibi", id: "yang dan di dengan untuk ini dari pada tidak dalam adalah itu",
    sq: "dhe të në një për që është me nga më ka janë", hr: "je i se na da su za koji od kao nije bio",
    sl: "je in se na da so za ki od kot pri bil", et: "ja on ei et see oli ka kui oma mis aga või",
    lv: "un ir ar no kas par arī bija tika uz kā lai", lt: "ir yra kad su iš buvo kaip tai bet apie jo dar",
    ca: "el els les que una amb per dels com més són va", vi: "và của là có không được trong một cho người với các",
  };
  const guess = (text, said) => {
    const n = r => (text.match(r) || []).length;
    const all = n(/\p{L}/gu);
    if (all < 40) return said;
    for (const [code, r] of [["ko", /\p{Script=Hangul}/gu], ["ja", /[\u3040-\u30ff]/gu], ["zh", /\p{Script=Han}/gu],
      ["el", /\p{Script=Greek}/gu], ["he", /\p{Script=Hebrew}/gu], ["th", /\p{Script=Thai}/gu], ["bn", /\p{Script=Bengali}/gu],
      ["ta", /\p{Script=Tamil}/gu], ["te", /\p{Script=Telugu}/gu], ["kn", /\p{Script=Kannada}/gu], ["ml", /\p{Script=Malayalam}/gu],
      ["gu", /\p{Script=Gujarati}/gu]])
      if (n(r) > all * (code == "ja" ? 0.15 : 0.4)) return said.startsWith(code) ? said : code;
    const base = said.slice(0, 2);
    if (n(/\p{Script=Cyrillic}/gu) > all * 0.4)
      return ["ru", "uk", "bg", "be", "sr"].includes(base) ? said : n(/[іїєґ]/gu) > all * 0.02 ? "uk" : "ru";
    if (n(/\p{Script=Arabic}/gu) > all * 0.4)
      return ["ar", "fa", "ur", "ug"].includes(base) ? said : n(/[پچژگ]/gu) > all * 0.01 ? "fa" : "ar";
    if (n(/\p{Script=Devanagari}/gu) > all * 0.4) return ["hi", "mr"].includes(base) ? said : "hi";
    if (n(/\p{Script=Latin}/gu) < all * 0.5) return said;
    const words = text.toLowerCase().match(/\p{L}+/gu) || [];
    const count = {};
    for (const w of words) count[w] = (count[w] || 0) + 1;
    const score = code => (WORDS[code] || "").split(" ").reduce((s, w) => s + (count[w] || 0), 0);
    const best = Object.keys(WORDS).map(c => [score(c), c]).sort((a, b) => b[0] - a[0])[0];
    // Many sites say they are in English and are not. The words decide when they are clear.
    return best[0] >= 4 && best[0] > words.length * 0.08 && best[0] > score(base) * 1.6 ? best[1] : said;
  };
  const look = () => {
    const root = document.documentElement;
    let text = "";
    for (const e of document.querySelectorAll("p,h1,h2,h3,li,td")) {
      if (text.length > 3000) break;
      if (e.childElementCount < 12) text += e.textContent.slice(0, 400) + " ";
    }
    if (text.length < 200 && document.body) text += document.body.textContent.slice(0, 2000);
    const meta = document.querySelector("meta[http-equiv='content-language' i]");
    const said = (root?.lang || meta?.content || "").trim().slice(0, 20);
    let read = false;
    try { read = document.contentType == "text/html" && isProbablyReaderable(document); } catch {}
    return { lang: guess(text, said), read, open: !!view, on };
  };

  // ---- Finding the text
  const esc = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const add = (parent, nodes) => {
    while (nodes.length && nodes[0].nodeType == 3 && !nodes[0].data.trim()) nodes.shift();
    while (nodes.length && nodes.at(-1).nodeType == 3 && !nodes.at(-1).data.trim()) nodes.pop();
    if (nodes.length == 1 && nodes[0].nodeType == 1) {
      if (!fixed(nodes[0])) add(nodes[0], [...nodes[0].childNodes].filter(n => n.nodeType == 1 || n.nodeType == 3));
      return;
    }
    const els = [], texts = [];
    const put = n => {
      if (n.nodeType == 3) {
        texts.push(n);
        return esc(n.data.replace(/\s+/g, " "));
      }
      if (n.nodeType != 1) return "";
      const i = els.push(n) - 1;
      if (fixed(n)) return n.localName == "br" ? `<br i="${i}">` : `<img i="${i}">`;
      return `<span i="${i}">${[...n.childNodes].map(put).join("")}</span>`;
    };
    const html = nodes.map(put).join("");
    const words = texts.filter(t => letters.test(t.data));
    if (!words.length || words.every(t => mine.get(t) === t.data) || html.length > 20000) return;
    units.push({ parent, nodes, els, texts, html });
  };
  const walk = parent => {
    let run = [];
    const flush = () => { if (run.length) add(parent, run); run = []; };
    for (const n of parent.childNodes) {
      if (n.nodeType == 3 || (n.nodeType == 1 && flows(n))) run.push(n);
      else if (n.nodeType == 1) {
        flush();
        if (n.shadowRoot) { walk(n.shadowRoot); see(n.shadowRoot); }
        walk(n);
      }
    }
    flush();
  };
  const seen = new WeakSet();
  const see = root => {
    if (watch && !seen.has(root)) {
      seen.add(root);
      watch.observe(root, { childList: true, characterData: true, subtree: true });
    }
  };
  const collect = () => {
    units = [];
    if (view) { walk(view.main); see(view.main); }
    if (document.body && !fixed(document.body)) { walk(document.body); see(document.body); }
    for (const e of document.querySelectorAll("input[placeholder],textarea[placeholder]"))
      if (letters.test(e.placeholder) && mine.get(e) !== e.placeholder) units.push({ field: e, html: esc(e.placeholder) });
    if (letters.test(document.title) && title?.now !== document.title) units.push({ head: true, html: esc(document.title) });
    // What the person sees comes first.
    const h = innerHeight, near = [], far = [];
    for (const u of units) {
      const r = (u.parent?.host || u.parent || u.field)?.getBoundingClientRect?.();
      (u.head || (r && r.bottom > 0 && r.top < h && r.width) ? near : far).push(u);
    }
    units = near.concat(far);
  };

  // ---- Putting text back
  const UN = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0" };
  const plain = s => s.replace(/&(#x?[0-9a-f]+|\w+);/gi, (all, n) => {
    if (n[0] != "#") return UN[n] ?? all;
    const c = n[1] == "x" || n[1] == "X" ? parseInt(n.slice(2), 16) : parseInt(n.slice(1));
    return c > 0 && c < 0x110000 ? String.fromCodePoint(c) : "";
  });
  const arrange = (parent, list, end) => {
    let at = list.map(n => n.parentNode == parent && n).find(Boolean) || end;
    for (const n of list) {
      while (at && at != end && at.nodeType == 8) at = at.nextSibling;
      if (n == at) at = at.nextSibling;
      else parent.insertBefore(n, at && at.parentNode == parent ? at : null);
    }
  };
  const apply = (u, html) => {
    if (u.head) {
      const old = title?.was ?? document.title;
      document.title = plain(html);
      title = { was: old, now: document.title };
      return;
    }
    if (u.field) {
      u.old = u.field.placeholder;
      u.field.placeholder = u.now = plain(html);
      mine.set(u.field, u.now);
      shown.push(u);
      return;
    }
    // The page may have changed while the text was away.
    if (!u.parent.isConnected || u.nodes.some(n => n.parentNode != u.parent)) return;
    const root = { out: [] }, stack = [root], used = new Set(), made = [];
    for (const [, close, tag, rest, text] of html.matchAll(/<(\/?)(\w+)([^>]*)>|([^<]+)/g)) {
      const top = stack.at(-1);
      if (text) { top.out.push(plain(text)); continue; }
      if (close) { if (stack.length > 1) stack.pop(); continue; }
      const i = +(rest.match(/i="?(\d+)/)?.[1] ?? -1);
      let e = u.els[i];
      const single = tag == "br" || tag == "img" || (e && fixed(e));
      if (e && used.has(i)) {
        // A word order that splits an element in two.
        e = single ? null : e.cloneNode(false);
        if (e) { e.removeAttribute("id"); made.push(e); }
      }
      used.add(i);
      const node = { el: e, out: [] };
      if (e) top.out.push(node);
      if (!single) stack.push(e ? node : { out: top.out });
    }
    // The engine drops the space beside a part that it does not translate.
    const space = (n, side) => n?.nodeType == 3 && (side ? /^\s/ : /\s$/).test(n.data);
    const mend = out => {
      out.forEach((o, i) => {
        if (typeof o == "string") return;
        if (!fixed(o.el)) return mend(o.out);
        if (typeof out[i + 1] == "string" && space(o.el.nextSibling, 1) && /^[\p{L}\p{N}]/u.test(out[i + 1])) out[i + 1] = " " + out[i + 1];
        if (typeof out[i - 1] == "string" && space(o.el.previousSibling, 0) && /[\p{L}\p{N}]$/u.test(out[i - 1])) out[i - 1] += " ";
      });
    };
    mend(root.out);
    u.were = u.texts.map(t => [t, t.data]);
    u.order = [[u.parent, u.nodes], ...u.els.filter(e => !fixed(e)).map(e => [e, [...e.childNodes]])];
    const free = new Map(u.order.map(([p, list]) => [p, list.filter(n => n.nodeType == 3)]));
    const fill = (parent, out, end) => {
      const list = [], texts = free.get(parent) || [];
      for (const o of out) {
        if (typeof o != "string") { list.push(o.el); continue; }
        let t = texts.find(t => t.data.trim()) || texts[0];
        if (t) texts.splice(texts.indexOf(t), 1);
        else { t = document.createTextNode(""); made.push(t); }
        t.data = o;
        mine.set(t, t.data);
        list.push(t);
      }
      for (const t of texts) { t.data = ""; mine.set(t, ""); list.push(t); }
      arrange(parent, list, end);
      for (const o of out) if (typeof o != "string" && !fixed(o.el)) fill(o.el, o.out, null);
    };
    const end = u.nodes.at(-1).nextSibling;
    // Nothing of the page may get lost, even if the answer left it out.
    u.els.forEach((e, i) => { if (!used.has(i) && u.nodes.includes(e)) root.out.push({ el: e, out: [] }); });
    fill(u.parent, root.out, end);
    u.els.forEach((e, i) => { if (!used.has(i) && !u.nodes.includes(e) && !fixed(e)) for (const t of free.get(e) || []) t.data = ""; });
    u.made = made;
    shown.push(u);
  };
  const undo = u => {
    if (u.field) { if (u.field.placeholder === u.now) u.field.placeholder = u.old; return; }
    for (const [t, was] of u.were) if (mine.get(t) === t.data || t.data === "") t.data = was;
    for (const n of u.made) n.remove();
    if (u.parent.isConnected)
      for (const [p, list] of u.order) {
        // Only what is still in this text. The page may have taken a part away.
        const here = list.filter(n => n.isConnected);
        const last = here.filter(n => n.parentNode == p).at(-1);
        arrange(p, here, last ? last.nextSibling : null);
      }
  };
  const start = (languages = pair) => {
    if (on) return;
    if (languages != pair) known.clear();
    pair = languages;
    on = true;
    watch = new MutationObserver(() => {
      if (!timer) timer = setTimeout(() => {
        timer = 0;
        if (!on) return;
        collect();
        if (units.length && wake) wake();
      }, 400);
    });
    collect();
  };
  const stop = () => {
    on = false;
    watch?.disconnect();
    watch = null;
    for (const u of shown.reverse()) try { undo(u); } catch {}
    if (title && document.title === title.now) document.title = title.was;
    title = null;
    (shown = []), (units = []), (batch = []), (mine = new WeakMap());
    clearTimeout(timer);
    timer = 0;
    wake?.();
  };
  // Gives the next pieces of text. With `wait` it answers only when there are some.
  const next = async wait => {
    for (;;) {
      if (!on) return null;
      batch = [];
      let size = 0;
      while (units.length && batch.length < 24 && size < 1600) {
        const u = units.shift();
        const old = known.get(u.html);
        if (old !== undefined) { try { apply(u, old); } catch {} continue; }
        batch.push(u);
        size += u.html.length;
      }
      watch?.takeRecords();
      if (batch.length || !wait) return batch.map(u => u.html);
      await new Promise(done => (wake = done));
      wake = null;
    }
  };
  const put = list => {
    if (!on) return;
    batch.forEach((u, i) => {
      if (typeof list[i] != "string" || !list[i].trim()) return;
      if (known.size > 20000) known.clear();
      known.set(u.html, list[i]);
      try { apply(u, list[i]); } catch {}
    });
    batch = [];
    watch?.takeRecords();
  };

  // ---- Reading mode
  const THEMES = [["#15141a", "#e6e3ee", "#b79cff", "#2a2833"], ["#f6efdf", "#3b3226", "#8a4b12", "#e4d9c0"], ["#ffffff", "#1f1e24", "#5b35c9", "#e8e6ee"]];
  const STYLE = `
    .page{position:absolute;inset:0;overflow:auto;background:var(--b);color:var(--t);font:var(--s)/1.65 Georgia,"Times New Roman",serif;outline:0;scrollbar-color:var(--l) var(--b)}
    main{max-width:42em;margin:0 auto;padding:70px 28px 120px;overflow-wrap:break-word}
    nav{position:fixed;top:14px;right:26px;display:flex;gap:6px;font:600 14px "Segoe UI",sans-serif;z-index:2}
    button{all:unset;box-sizing:border-box;min-width:34px;height:34px;padding:0 9px;border-radius:9px;background:var(--l);color:var(--t);text-align:center;cursor:pointer}
    button:hover,button:focus-visible{outline:2px solid var(--a)}
    .dot{min-width:34px;padding:0;border:1px solid var(--a)}
    h1{font-size:1.75em;line-height:1.22;margin:0 0 .35em}h2{font-size:1.35em}h3{font-size:1.15em}h1,h2,h3,h4{font-family:"Segoe UI",sans-serif;line-height:1.3}
    .by{font:14px "Segoe UI",sans-serif;opacity:.72;margin:0 0 2.2em;padding-bottom:1.2em;border-bottom:1px solid var(--l)}
    a{color:var(--a)}img,video,svg{max-width:100%;height:auto;border-radius:6px}figure{margin:1.6em 0}figcaption{font-size:.8em;opacity:.75}
    pre,code{font:.86em/1.5 Consolas,monospace;background:var(--l);border-radius:6px}pre{padding:12px 14px;overflow:auto}code{padding:1px 4px}pre code{padding:0}
    blockquote{margin:1.4em 0;padding-left:1.1em;border-left:3px solid var(--a);opacity:.9}
    table{border-collapse:collapse;display:block;overflow:auto;font-size:.88em}td,th{border:1px solid var(--l);padding:6px 9px}hr{border:0;border-top:1px solid var(--l)}`;
  const ATTRS = new Set("href src srcset sizes alt title colspan rowspan lang dir datetime poster controls start type".split(" "));
  const clean = root => {
    for (const e of root.querySelectorAll("script,style,link,meta,base,svg,canvas,iframe,frame,object,embed,applet,form,input,button,select,textarea,template,noscript,dialog")) e.remove();
    for (const e of [root, ...root.querySelectorAll("*")]) {
      const keep = e.matches("[translate=no],.notranslate");
      for (const a of [...e.attributes]) {
        const link = a.name == "href" || a.name == "src" || a.name == "poster";
        if (!ATTRS.has(a.name) || (link && !/^(https?:|data:image\/|blob:)/i.test(a.value.trim()))) e.removeAttribute(a.name);
      }
      if (keep) e.setAttribute("translate", "no");
    }
  };
  const el = (name, text, look) => {
    const e = document.createElement(name);
    if (text) e.textContent = text;
    if (look) e.className = look;
    return e;
  };
  const read = (size, theme) => {
    if (view) return shut();
    // The article is taken from the original, and translated again from memory.
    const again = on;
    if (again) stop();
    let a = null;
    try { a = new Readability(document.cloneNode(true), { serializer: e => e }).parse(); } catch {}
    if (!a?.content || (a.textContent || "").trim().length < 140) {
      if (again) start();
      return false;
    }
    clean(a.content);
    const host = el("div"), root = host.attachShadow({ mode: "closed" }), page = el("div", "", "page"), main = el("main"), nav = el("nav");
    for (const [k, v] of Object.entries({ all: "initial", position: "fixed", inset: "0", width: "100vw", height: "100vh", "max-width": "none", "max-height": "none", margin: "0", padding: "0", border: "0", display: "block", "z-index": "2147483647" }))
      host.style.setProperty(k, v, "important");
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(STYLE);
    root.adoptedStyleSheets = [sheet];
    main.append(el("h1", a.title || document.title));
    const minutes = Math.max(1, Math.round((a.textContent.match(/\S+/g) || []).length / 220));
    main.append(el("p", [a.byline, a.siteName || location.hostname, `${minutes} min`].filter(Boolean).map(s => s.trim().slice(0, 120)).join("  ·  "), "by"));
    main.append(document.importNode(a.content, true));
    main.lang = a.lang || document.documentElement.lang;
    if (a.dir) main.dir = a.dir;
    const paint = () => {
      const [b, t, c, l] = THEMES[theme] || THEMES[(theme = 0)];
      for (const [k, v] of [["--b", b], ["--t", t], ["--a", c], ["--l", l], ["--s", size + "px"]]) page.style.setProperty(k, v);
    };
    const button = (text, name, act, look) => {
      const b = el("button", text, look);
      b.title = name;
      b.tabIndex = 0;
      b.addEventListener("click", e => { if (e.isTrusted) act(); });
      nav.append(b);
      return b;
    };
    const change = () => { paint(); view?.tell({ size, theme, open: true }); };
    button("A−", "Smaller text", () => { size = Math.max(14, size - 1); change(); });
    button("A+", "Larger text", () => { size = Math.min(32, size + 1); change(); });
    ["Dark", "Sepia", "Light"].forEach((n, i) => (button("", n, () => { theme = i; change(); }, "dot").style.background = THEMES[i][0]));
    button("✕", "Close reading mode (Esc)", () => shut());
    page.tabIndex = -1;
    page.append(nav, main);
    root.append(page);
    paint();
    page.addEventListener("keydown", e => {
      if (e.key == "Escape") shut();
      e.stopPropagation();
    });
    const old = document.documentElement.style.overflow;
    document.documentElement.style.overflow = "hidden";
    document.documentElement.append(host);
    // Above everything, also above what the page put on top.
    try { host.popover = "manual"; host.showPopover(); } catch {}
    page.focus({ preventScroll: true });
    view = { host, main, old, told: [], tell(v) { this.told.push(v); this.hear?.(); } };
    addEventListener("popstate", shut);
    if (again) start();
    return true;
  };
  const shut = () => {
    if (!view) return false;
    const v = view;
    view = null;
    removeEventListener("popstate", shut);
    v.host.remove();
    document.documentElement.style.overflow = v.old;
    v.tell({ open: false });
    return false;
  };
  // Answers when the person changes something in the reading view or closes it.
  const heard = async () => {
    const v = view;
    if (!v) return { open: false };
    if (!v.told.length) await new Promise(done => (v.hear = done));
    const last = v.told.at(-1);
    v.told = [];
    return last;
  };
  return { look, start, stop, next, put, read, heard, open: () => !!view, on: () => on, ready: () => typeof Readability == "function" };
})();
