// Runs in every page and frame before the page's own code. protection.rs fills in SECRET, FINGERS and EXEMPT.
(() => {
  const call = Reflect.apply;
  let host = "";
  try { host = new URL(location.ancestorOrigins.length ? location.ancestorOrigins[location.ancestorOrigins.length - 1] : location.origin).hostname.replace(/\.$/, ""); } catch {}
  // The person turned the Shield off for this site.
  if (EXEMPT.includes(host)) return;

  // A proxy still works like the function of the browser, and prints the same text.
  const real = new WeakMap();
  const wrap = (type, name, act) => {
    const d = type && Object.getOwnPropertyDescriptor(type.prototype, name);
    if (!d || typeof d.value != "function") return;
    const own = d.value;
    d.value = new Proxy(own, { apply: (f, self, args) => act(f, self, args) });
    real.set(d.value, own);
    Object.defineProperty(type.prototype, name, d);
  };
  let plain = false;
  // Only where something was changed at all.
  const hide = () => { if (!plain) { plain = true; wrap(window.Function, "toString", (f, self, args) => call(f, real.get(self) || self, args)); } };

  // ---- Fingerprinting
  // What a page draws or plays comes back changed by less than anyone can see or hear. The change is different
  // on each site and after each start of ViewZero, and always the same in between, so it cannot be averaged out.
  const fingers = () => {
    hide();
    let seed = 0x811c9dc5;
    for (const c of "SECRET" + host) seed = Math.imul(seed ^ c.charCodeAt(0), 0x01000193);
    const mix = n => { n = Math.imul(n ^ (n >>> 15) ^ seed, 0x2c1b3c6d); n = Math.imul(n ^ (n >>> 12), 0x297a2d39); return (n ^ (n >>> 15)) >>> 0; };
    const mod = (n, m) => ((n % m) + m) % m;
    // Sets the last bit of one colour in every thirteenth dot. Doing it twice changes nothing more.
    const dots = (data, w, h, left, top) => {
      for (let y = 0; y < h; y++) {
        const row = mix(top + y);
        for (let x = mod((row % 13) - left, 13); x < w; x += 13) {
          const at = (y * w + x) * 4;
          if (!data[at + 3]) continue;
          const r = mix(row + left + x), k = at + (r >>> 8) % 3;
          data[k] = (data[k] & 254) | (r & 1);
        }
      }
    };
    // Tools that pick a colour read a few dots, and need the real ones. A large picture is somebody's work and not a
    // fingerprint, so it stays exact too.
    const FEW = 64, LARGE = 1 << 18;
    const small = c => !!c && c.width * c.height <= LARGE;
    const read = {};
    for (const T of [window.CanvasRenderingContext2D, window.OffscreenCanvasRenderingContext2D]) {
      if (!T) continue;
      read[T.name] = T.prototype.getImageData;
      wrap(T, "getImageData", (f, self, args) => {
        const i = call(f, self, args);
        if (small(self.canvas) && i.width * i.height >= FEW && i.data instanceof Uint8ClampedArray) dots(i.data, i.width, i.height, Math.min(args[0], args[0] + args[2]) | 0, Math.min(args[1], args[1] + args[3]) | 0);
        return i;
      });
    }
    const copied = (from, make) => {
      const w = from.width, h = from.height;
      if (w * h < FEW || !small(from)) return from;
      try {
        const c = make(w, h), g = c.getContext("2d");
        g.drawImage(from, 0, 0);
        const i = call(read[g.constructor.name], g, [0, 0, w, h]);
        dots(i.data, w, h, 0, 0);
        g.putImageData(i, 0, 0);
        return c;
      } catch { return from; }
    };
    const create = document.createElement;
    const canvas = (w, h) => { const c = call(create, document, ["canvas"]); c.width = w; c.height = h; return c; };
    const picture = (f, self, args) => call(f, self instanceof HTMLCanvasElement ? copied(self, canvas) : self, args);
    wrap(window.HTMLCanvasElement, "toDataURL", picture);
    wrap(window.HTMLCanvasElement, "toBlob", picture);
    const Off = window.OffscreenCanvas;
    wrap(Off, "convertToBlob", (f, self, args) => call(f, self instanceof Off ? copied(self, (w, h) => new Off(w, h)) : self, args));
    for (const T of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) wrap(T, "readPixels", (f, self, args) => {
      const out = call(f, self, args), [x, y, w, h, format, type, data] = args;
      if (args.length == 7 && small(self.canvas) && format == 6408 && type == 5121 && data && data.length >= w * h * 4 && w * h >= FEW) dots(data, w, h, x | 0, y | 0);
      return out;
    });
    // Sound: one value in seventeen, by about a millionth. Silence stays silent.
    const sound = data => {
      let any = false;
      for (let n = seed & 7; n < data.length; n += 17) {
        const v = data[n];
        if (v && Number.isFinite(v)) { data[n] = v * (1 + ((mix(n) % 1000) - 499.5) * 4e-9 + (mix(n) & 1 ? 3e-7 : -3e-7)); any = true; }
      }
      return any;
    };
    const done = new WeakMap();
    const channel = window.AudioBuffer?.prototype.getChannelData;
    const heard = (self, k, data) => {
      const past = done.get(self) || new Set();
      if (!past.has(k) && sound(data)) done.set(self, past.add(k));
      return data;
    };
    wrap(window.AudioBuffer, "getChannelData", (f, self, args) => heard(self, args[0] >>> 0, call(f, self, args)));
    wrap(window.AudioBuffer, "copyFromChannel", (f, self, args) => {
      try { heard(self, args[1] >>> 0, call(channel, self, [args[1]])); } catch {}
      return call(f, self, args);
    });
    for (const name of ["getFloatFrequencyData", "getFloatTimeDomainData"]) wrap(window.AnalyserNode, name, (f, self, args) => { const out = call(f, self, args); sound(args[0]); return out; });
    // Facts about the device that other browsers do not give away either.
    delete Navigator.prototype.getBattery;
    delete Navigator.prototype.deviceMemory;
  };

  // ---- Adverts on YouTube
  // YouTube sends its list of adverts in the same answer as the video. The list is taken out before the player
  // reads it, so there is no advert to show or to skip.
  const youtube = () => {
    hide();
    const LISTS = ["adPlacements", "adSlots", "playerAds", "adBreakHeartbeatParams"];
    const player = r => { if (r && typeof r == "object") for (const n of LISTS) if (n in r) delete r[n]; };
    const short = e => e?.command?.reelWatchEndpoint?.adClientParams?.isAd;
    // Where YouTube planned an advert, its server also holds the video back for a while, even when nobody shows the
    // advert. So the page asks for the video without adverts, the way YouTube itself does for previews.
    const ask = q => {
      const c = q?.playbackContext?.contentPlaybackContext;
      if (c && typeof c == "object") c.isInlinePlaybackNoAd = true;
    };
    // The adverts between the videos on a page, in search and beside a video.
    const BOXES = ["adSlotRenderer", "searchPyvRenderer", "promotedVideoRenderer", "promotedSparklesWebRenderer", "promotedSparklesTextSearchRenderer", "displayAdRenderer", "inFeedAdLayoutRenderer", "actionCompanionAdRenderer", "playerLegacyDesktopWatchAdsRenderer"];
    const box = v => BOXES.some(n => n in v) || v.targetId == "engagement-panel-ads" || v.engagementPanelSectionListRenderer?.targetId == "engagement-panel-ads";
    const advert = v => v !== null && typeof v == "object" && (box(v) || (v.richItemRenderer?.content && box(v.richItemRenderer.content)));
    const page = top => {
      const open = [top];
      while (open.length) {
        const v = open.pop();
        if (Array.isArray(v)) {
          if (v.some(advert)) v.splice(0, v.length, ...v.filter(e => !advert(e)));
        } else for (const n in v) if (advert(v[n])) delete v[n];
        for (const n in v) if (v[n] !== null && typeof v[n] == "object") open.push(v[n]);
      }
    };
    const clean = data => {
      try {
        // Some answers hold several parts. A long list is something else.
        const parts = Array.isArray(data) ? (data.length < 50 ? data : []) : [data];
        for (const p of parts) if (p && typeof p == "object") {
          if (p.responseContext) page(p);
          player(p);
          player(p.playerResponse);
          player(p.endpoint?.watchEndpoint?.unserializedPrefetchData?.playerResponse);
          for (const s of [p, p.reelWatchSequenceResponse]) if (Array.isArray(s?.entries) && s.entries.some(short)) s.entries = s.entries.filter(e => !short(e));
        }
      } catch {}
      return data;
    };
    wrap({ prototype: JSON }, "stringify", (f, self, args) => {
      const v = args[0];
      if (v !== null && typeof v == "object" && (v.playbackContext || v.playerRequest)) try { ask(v); ask(v.playerRequest); } catch {}
      return call(f, self, args);
    });
    wrap({ prototype: JSON }, "parse", (f, self, args) => clean(call(f, self, args)));
    wrap(window.Response, "json", (f, self, args) => call(f, self, args).then(clean));
    const d = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, "response"), own = d.get;
    d.get = new Proxy(own, { apply: (f, self, args) => { const r = call(f, self, args); return self.responseType == "json" ? clean(r) : r; } });
    real.set(d.get, own);
    Object.defineProperty(XMLHttpRequest.prototype, "response", d);
    // The first video and the first list of a page come inside the page itself.
    for (const n of ["ytInitialPlayerResponse", "ytInitialData", "ytInitialReelWatchSequenceResponse"]) {
      let now;
      Object.defineProperty(window, n, { get: () => now, set: v => { now = clean(v); }, enumerable: true, configurable: true });
    }
  };

  // ---- Privacy
  const quiet = () => {
    // Asks sites not to sell or share data. It has legal weight in some places.
    const d = Object.getOwnPropertyDescriptor(Navigator.prototype, "onLine");
    if (!("globalPrivacyControl" in navigator)) Object.defineProperty(Navigator.prototype, "globalPrivacyControl", { get: new Proxy(d.get, { apply: () => true }), enumerable: true, configurable: true });
    // Functions of the engine that exist to measure and choose adverts.
    for (const T of ["HTMLAnchorElement", "HTMLAreaElement", "HTMLImageElement", "HTMLScriptElement"]) if (window[T]) delete window[T].prototype.attributionSrc;
    for (const n of ["browsingTopics", "hasPrivateToken", "hasRedemptionRecord"]) delete Document.prototype[n];
    for (const n of ["joinAdInterestGroup", "leaveAdInterestGroup", "clearOriginJoinedAdInterestGroups", "updateAdInterestGroups", "runAdAuction", "createAuctionNonce", "getInterestGroupAdAuctionData"]) delete Navigator.prototype[n];
  };
  try { quiet(); } catch {}
  if (FINGERS) try { fingers(); } catch {}
  if (/^https:\/\/([a-z0-9-]+\.)*(youtube|youtube-nocookie|youtubekids)\.com$/.test(self.origin)) try { youtube(); } catch {}
  // LINUX
})();
