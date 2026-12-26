// The chrome.* calls for extensions. WebKitGTK has none, so this talks to ViewZero itself.
// It runs in the extension's own pages, and in its own world beside each web page.
(C) => {
  const port0 = globalThis.webkit?.messageHandlers?.[C.handler];
  if (!port0 || globalThis[C.key]) return;
  const post = port0.postMessage.bind(port0);
  const { parse, stringify } = JSON;
  const call = async (op, args) => {
    const r = parse(await post(stringify({ key: C.key, op, args: args ?? null })));
    if (r.error) throw new Error(r.error);
    return r.value;
  };
  const say = (op, args) => { call(op, args).catch(() => {}); };
  const page = C.kind !== "content";
  const own = `chrome-extension://${C.id}/`;
  const copy = (v) => (v === undefined ? undefined : parse(stringify(v) ?? "null"));

  // ---- Answers as a promise or through a function
  let lastError;
  const both = (work) => (...a) => {
    const done = typeof a.at(-1) === "function" ? a.pop() : null;
    const p = (async () => work(...a))();
    if (!done) return p;
    p.then((v) => done(v), (e) => {
      lastError = { message: String(e?.message ?? e) };
      try { done(); } finally { lastError = undefined; }
    });
  };
  const events = {};
  const event = (name) => events[name] ??= (() => {
    const all = new Set();
    const e = {
      addListener: (f) => { if (typeof f === "function") all.add(f); },
      removeListener: (f) => { all.delete(f); },
      hasListener: (f) => all.has(f),
      hasListeners: () => all.size > 0,
      addRules() {}, removeRules() {}, getRules() {},
    };
    Object.defineProperty(e, "fire", { value: (...a) => [...all].map((f) => {
      try { return f(...a); } catch (error) { console.error(error); }
    }) });
    return e;
  })();
  // A call that Linux does not have answers with nothing instead of stopping the extension.
  const soft = (space, has) => new Proxy(has, {
    get(t, k) {
      if (k in t || typeof k === "symbol" || k === "then" || k === "toJSON") return t[k];
      if (/^on[A-Z]/.test(k)) return t[k] = event(`${space}.${k}`);
      if (/^[A-Z]/.test(k)) return t[k] = new Proxy({}, { get: (_, n) => (typeof n === "string" ? n.toLowerCase() : undefined) });
      // A question for a list gets an empty one.
      const list = /^(getAll|get.*(List|s)$|search$|query$)/.test(k);
      return t[k] = both(async () => (list ? [] : undefined));
    },
  });

  // ---- Ports
  const ports = new Map();
  const port = (n, name, sender) => {
    const [message, closed] = [event(`port${n}.m`), event(`port${n}.c`)];
    const p = {
      name, sender, onMessage: message, onDisconnect: closed,
      postMessage(m) {
        if (!ports.has(n)) throw new Error("Attempting to use a disconnected port object");
        say("port", { n, m: copy(m) ?? null });
      },
      disconnect() { if (ports.delete(n)) say("closed", { n }); },
    };
    ports.set(n, p);
    return p;
  };
  const join = (to, info) => {
    const n = `${C.kind}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
    const p = port(n, info?.name ?? "", undefined);
    call("connect", { ...to, n, name: p.name }).catch((e) => {
      lastError = { message: e.message };
      if (ports.delete(n)) p.onDisconnect.fire(p);
      lastError = undefined;
    });
    return p;
  };

  // ---- Storage
  const area = (name) => {
    const changed = event(`storage.${name}`);
    return {
      get: both(async (keys) => {
        const plain = keys && typeof keys === "object" && !Array.isArray(keys);
        const list = keys == null ? null : plain ? Object.keys(keys) : [].concat(keys);
        const found = await call("get", { area: name, keys: list });
        return plain ? { ...keys, ...found } : found;
      }),
      getKeys: both(async () => Object.keys(await call("get", { area: name, keys: null }))),
      set: both((items) => call("set", { area: name, items: copy(items) ?? {} })),
      remove: both((keys) => call("remove", { area: name, keys: [].concat(keys) })),
      clear: both(() => call("remove", { area: name, keys: null })),
      getBytesInUse: both(async (keys) => stringify(await call("get", { area: name, keys: keys == null ? null : [].concat(keys) })).length),
      setAccessLevel: both(async () => undefined),
      onChanged: changed,
      QUOTA_BYTES: name === "sync" ? 102400 : 10485760, QUOTA_BYTES_PER_ITEM: 8192, MAX_ITEMS: 512,
      MAX_WRITE_OPERATIONS_PER_HOUR: 1800, MAX_WRITE_OPERATIONS_PER_MINUTE: 120,
    };
  };

  // ---- Texts
  const text = (name, more) => {
    const fixed = { "@@extension_id": C.id, "@@ui_locale": C.lang, "@@bidi_dir": "ltr", "@@bidi_reversed_dir": "rtl", "@@bidi_start_edge": "left", "@@bidi_end_edge": "right" };
    if (name in fixed) return fixed[name];
    const found = C.texts[String(name).toLowerCase()];
    if (!found) return "";
    const list = more == null ? [] : [].concat(more);
    const put = (s) => s.replace(/\$(\$|[1-9])/g, (_, n) => (n === "$" ? "$" : String(list[n - 1] ?? "")));
    return put(found[0].replace(/\$([a-z0-9_@]+)\$/gi, (all, n) => found[1]?.[n.toLowerCase()] ?? all));
  };

  const runtime = {
    id: C.id,
    get lastError() { return lastError; },
    getURL: (p) => own + String(p).replace(/^\//, ""),
    getManifest: () => copy(C.manifest),
    sendMessage: both((...a) => {
      // The first word may be the id of an extension.
      if (a.length > 1 && typeof a[0] === "string" && /^[a-p]{32}$/.test(a[0])) a.shift();
      return call("send", { m: copy(a[0]) ?? null });
    }),
    connect: (...a) => join({}, a.find((x) => x && typeof x === "object")),
    onMessage: event("runtime.onMessage"),
    onConnect: event("runtime.onConnect"),
    PlatformOs: { LINUX: "linux", MAC: "mac", WIN: "win", ANDROID: "android", CROS: "cros" },
    OnInstalledReason: { INSTALL: "install", UPDATE: "update", CHROME_UPDATE: "chrome_update" },
    ContextType: { TAB: "TAB", POPUP: "POPUP", BACKGROUND: "BACKGROUND", OFFSCREEN_DOCUMENT: "OFFSCREEN_DOCUMENT" },
  };
  const chrome = {
    runtime: soft("runtime", runtime),
    storage: { local: area("local"), sync: area("sync"), session: area("session"), managed: area("managed"), onChanged: event("storage.onChanged") },
    i18n: {
      getMessage: text,
      getUILanguage: () => C.lang.replace("_", "-"),
      getAcceptLanguages: both(async () => [...navigator.languages]),
      detectLanguage: both(async () => ({ isReliable: false, languages: [] })),
    },
    extension: { getURL: runtime.getURL, inIncognitoContext: false, getBackgroundPage: () => null, getViews: () => (page ? [globalThis] : []), isAllowedIncognitoAccess: both(async () => false), isAllowedFileSchemeAccess: both(async () => false) },
  };

  if (page) {
    Object.assign(runtime, {
      getPlatformInfo: both(async () => ({ os: "linux", arch: "x86-64", nacl_arch: "x86-64" })),
      openOptionsPage: both(() => call("options")),
      reload: () => say("restart"),
      getBackgroundPage: both(async () => null),
      getContexts: both(() => call("contexts")),
      connectNative: () => { throw new Error("Other programs cannot be reached on Linux."); },
      sendNativeMessage: both(async () => { throw new Error("Other programs cannot be reached on Linux."); }),
    });
    // Functions go to the page as text, with their arguments.
    const inject = (how) => both((o) => {
      const { func, function: old, args, files, css, target, world, origin } = o;
      const f = func ?? old;
      return call(how, { tab: target?.tabId, files: files ?? null, css: css ?? null, world: world ?? "ISOLATED", code: f ? `return await (${f})(...${stringify(args ?? [])})` : null, origin });
    });
    const legacy = (how) => both((...a) => {
      const o = a.pop() ?? {};
      return call(how, { tab: a[0], files: o.file ? [o.file] : null, css: how === "style" ? o.code ?? null : null, world: "ISOLATED", code: null, source: how === "run" ? o.code ?? null : null })
        .then((r) => r?.map((x) => x.result));
    });
    chrome.tabs = soft("tabs", {
      TAB_ID_NONE: -1,
      query: both((q) => call("tabs", q ?? {})),
      get: both((id) => call("tab", { id })),
      getCurrent: both(async () => undefined),
      create: both((o) => call("open", { url: o?.url ? new URL(o.url, own).href : "", active: o?.active !== false })),
      update: both((...a) => { const o = a.pop(); return call("update", { id: a[0], url: o.url ? new URL(o.url, own).href : null, active: !!(o.active ?? o.highlighted), muted: o.muted ?? null }); }),
      remove: both((ids) => call("close", { ids: [].concat(ids) })),
      reload: both((id) => call("reload", { id: typeof id === "number" ? id : null })),
      goBack: both((id) => call("history", { id, by: -1 })),
      goForward: both((id) => call("history", { id, by: 1 })),
      sendMessage: both((tab, m) => call("send", { tab, m: copy(m) ?? null })),
      connect: (tab, info) => join({ tab }, info),
      executeScript: legacy("run"),
      insertCSS: legacy("style"),
      detectLanguage: both(async () => "und"),
      captureVisibleTab: both(async () => { throw new Error("Not available on Linux."); }),
    });
    chrome.scripting = soft("scripting", {
      executeScript: inject("run"), insertCSS: inject("style"), removeCSS: inject("unstyle"),
      registerContentScripts: both((list) => call("register", { list })),
      updateContentScripts: both((list) => call("register", { list })),
      unregisterContentScripts: both((f) => call("unregister", { ids: f?.ids ?? null })),
      getRegisteredContentScripts: both((f) => call("registered", { ids: f?.ids ?? null })),
    });
    const win = { id: 1, focused: true, type: "normal", state: "normal", incognito: false, alwaysOnTop: false, top: 0, left: 0, width: 1280, height: 800 };
    const full = async (o) => (o?.populate ? { ...win, tabs: await call("tabs", {}) } : { ...win });
    chrome.windows = soft("windows", {
      WINDOW_ID_NONE: -1, WINDOW_ID_CURRENT: -2,
      get: both((_, o) => full(o)), getCurrent: both(full), getLastFocused: both(full), getAll: both(async (o) => [await full(o)]),
      create: both(async (o) => { for (const url of [].concat(o?.url ?? [])) await call("open", { url: new URL(url, own).href, active: true }); return { ...win }; }),
      update: both(async () => ({ ...win })),
    });
    const action = soft("action", {
      setPopup: both((o) => call("setpopup", { page: o?.popup ?? "" })),
      getPopup: both(() => call("getpopup")),
      openPopup: both(() => call("showpopup")),
      isEnabled: both(async () => true),
      getUserSettings: both(async () => ({ isOnToolbar: true })),
      getBadgeText: both(async () => ""), getTitle: both(async () => C.manifest.name),
      onClicked: event("action.onClicked"),
    });
    for (const k of ["action", "browserAction", "pageAction"]) chrome[k] = action;
    chrome.permissions = soft("permissions", {
      contains: both((o) => call("allowed", { permissions: o?.permissions ?? [], origins: o?.origins ?? [] })),
      request: both((o) => call("allowed", { permissions: o?.permissions ?? [], origins: o?.origins ?? [] })),
      getAll: both(async () => ({ permissions: C.manifest.permissions ?? [], origins: C.manifest.host_permissions ?? [] })),
      remove: both(async () => false),
    });
    chrome.commands = soft("commands", { getAll: both(async () => Object.entries(C.manifest.commands ?? {}).map(([name, c]) => ({ name, description: c.description ?? "", shortcut: "" }))) });
    const has = new Set([].concat(C.manifest.permissions ?? [], C.manifest.optional_permissions ?? []));
    // ---- Alarms live in the background page, because the others close.
    const clocks = new Map();
    const alarms = {
      create(name, o) {
        alarms.clear(name);
        const every = o.periodInMinutes ? Math.max(o.periodInMinutes, 0.5) * 60000 : 0;
        const at = o.when ?? Date.now() + (o.delayInMinutes ?? o.periodInMinutes ?? 0) * 60000;
        const a = { name, scheduledTime: at, ...(every ? { periodInMinutes: every / 60000 } : {}) };
        const wait = () => {
          // One timer cannot wait longer than about 24 days.
          a.timer = setTimeout(() => {
            if (Date.now() < a.scheduledTime) return wait();
            if (every) { a.scheduledTime = Date.now() + every; wait(); } else clocks.delete(name);
            const { timer, ...plain } = a;
            event("alarms.onAlarm").fire(plain);
          }, Math.min(Math.max(a.scheduledTime - Date.now(), 0), 2 ** 31 - 1));
        };
        clocks.set(name, a);
        wait();
      },
      clear(name) { clearTimeout(clocks.get(name)?.timer); return clocks.delete(name); },
      all: () => [...clocks.values()].map(({ timer, ...a }) => a),
    };
    if (has.has("alarms")) {
      const here = C.kind === "background";
      chrome.alarms = soft("alarms", {
        create: both(async (...a) => { const o = a.pop(); const name = a[0] ?? ""; if (here) alarms.create(name, o); else await call("alarm", { name, o }); }),
        get: both(async (name) => alarms.all().find((a) => a.name === (name ?? ""))),
        getAll: both(async () => alarms.all()),
        clear: both(async (name) => alarms.clear(name ?? "")),
        clearAll: both(async () => { for (const n of [...clocks.keys()]) alarms.clear(n); return true; }),
      });
      events.alarm = { fire: ({ name, o }) => alarms.create(name, o) };
    }
    if (has.has("notifications")) chrome.notifications = soft("notifications", {
      create: both(async (...a) => { const o = a.pop(); const id = a[0] ?? String(Date.now()); await call("notify", { title: o.title ?? "", text: o.message ?? "" }); return id; }),
      getPermissionLevel: both(async () => "granted"),
    });
    if (has.has("downloads")) chrome.downloads = soft("downloads", { download: both((o) => call("download", { url: new URL(o.url, own).href })) });
    if (has.has("offscreen")) chrome.offscreen = soft("offscreen", {
      createDocument: both((o) => new Promise((done) => {
        const f = document.createElement("iframe");
        f.id = "viewzero-offscreen";
        f.onload = () => done();
        f.src = new URL(o.url, own).href;
        document.documentElement.append(f);
      })),
      closeDocument: both(async () => { document.getElementById("viewzero-offscreen")?.remove(); }),
      hasDocument: both(async () => !!document.getElementById("viewzero-offscreen")),
      Reason: new Proxy({}, { get: (_, k) => k }),
    });
    const lists = { getDynamicRules: [], getSessionRules: [], getEnabledRulesets: [], getAvailableStaticRuleCount: 0, getMatchedRules: { rulesMatchedInfo: [] } };
    const empty = Object.fromEntries(Object.entries(lists).map(([k, v]) => [k, both(async () => v)]));
    if (has.has("contextMenus")) chrome.contextMenus = soft("contextMenus", { ACTION_MENU_TOP_LEVEL_LIMIT: 6, create: (o, done) => { done?.(); return o?.id ?? 1; } });
    for (const name of ["declarativeNetRequest", "declarativeNetRequestWithHostAccess"]) if (has.has(name)) chrome.declarativeNetRequest = soft("declarativeNetRequest", { ...empty, isRegexSupported: both(async () => ({ isSupported: true })) });
    if (has.has("cookies")) chrome.cookies = soft("cookies", { getAll: both(async () => []), get: both(async () => null), getAllCookieStores: both(async () => []) });
    for (const name of ["webRequest", "webNavigation", "history", "bookmarks", "topSites", "sessions", "idle", "management", "privacy", "proxy", "fontSettings", "sidePanel", "tabGroups", "tts", "identity", "omnibox", "power", "contentSettings", "browsingData", "favicon", "search", "readingList", "userScripts", "webAuthenticationProxy", "gcm", "instanceID", "system.display"]) {
      if (has.has(name) && !chrome[name]) chrome[name] = soft(name, {});
    }
    if (chrome.idle) chrome.idle.queryState = both(async () => "active");
    if (C.kind === "background") {
      // What a background program expects around itself in Chrome.
      Object.assign(globalThis, {
        skipWaiting: async () => {},
        clients: { matchAll: async () => [], claim: async () => {}, get: async () => undefined, openWindow: (url) => call("open", { url: new URL(url, own).href, active: true }) },
        registration: { scope: own, active: { state: "activated" }, addEventListener() {}, showNotification: (title, o) => call("notify", { title, text: o?.body ?? "" }), unregister: async () => false },
        importScripts(...all) {
          for (const file of all) {
            const get = new XMLHttpRequest();
            get.open("GET", new URL(file, C.base), false);
            get.send();
            (0, eval)(get.responseText + `\n//# sourceURL=${file}`);
          }
        },
      });
      addEventListener("load", () => setTimeout(() => say("ready"), 0));
    } else {
      window.close = () => say("shut");
    }
    if (C.kind === "popup" && top === window) {
      let last = "";
      const tell = () => {
        const b = document.body;
        if (!b) return;
        const [r, s] = [b.getBoundingClientRect(), getComputedStyle(b)];
        const w = Math.ceil(Math.max(b.scrollWidth, r.width) + parseFloat(s.marginLeft) + parseFloat(s.marginRight));
        const h = Math.ceil(Math.max(b.scrollHeight, r.height) + parseFloat(s.marginTop) + parseFloat(s.marginBottom));
        if (last !== (last = `${w} ${h}`)) say("size", { w, h });
      };
      addEventListener("DOMContentLoaded", () => {
        tell();
        new ResizeObserver(tell).observe(document.body);
        new MutationObserver(tell).observe(document.body, { subtree: true, childList: true, attributes: true });
      });
      addEventListener("load", tell);
    }
  }

  // ---- What ViewZero tells this place
  const hear = (kind, d) => {
    if (kind === "message") {
      let [done, waits] = [false, false];
      const answer = (v) => {
        if (done) return;
        done = true;
        say("answer", { n: d.n, value: copy(v) ?? null });
      };
      const e = event("runtime.onMessage");
      if (!e.hasListeners()) return say("answer", { n: d.n, empty: true });
      for (const r of e.fire(d.m, d.sender, answer)) {
        if (r === true) waits = true;
        else if (typeof r?.then === "function") { waits = true; r.then(answer, () => answer()); }
      }
      if (!done && !waits) say("answer", { n: d.n, none: true });
    } else if (kind === "connect") {
      if (!event("runtime.onConnect").hasListeners()) return say("closed", { n: d.n, empty: true });
      event("runtime.onConnect").fire(port(d.n, d.name, d.sender));
    } else if (kind === "port") {
      const p = ports.get(d.n);
      p?.onMessage.fire(d.m, p);
    } else if (kind === "closed") {
      const p = ports.get(d.n);
      if (p && ports.delete(d.n)) p.onDisconnect.fire(p);
    } else if (kind === "changed") {
      event("storage.onChanged").fire(d.changes, d.area);
      event(`storage.${d.area}`).fire(d.changes, d.area);
    } else events[kind]?.fire(...[].concat(d));
    // Frames of the same extension listen too.
    if (page && kind !== "message") for (let i = 0; i < frames.length; i++) try { frames[i][C.key]?.(kind, d); } catch {}
  };
  Object.defineProperty(globalThis, C.key, { value: hear });
  Object.defineProperty(globalThis, "chrome", { value: chrome, configurable: true, writable: true });
}
