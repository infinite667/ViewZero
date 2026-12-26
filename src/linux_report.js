// Reports what did not load, in a world of its own that the page cannot reach. See linux_shield.rs.
(() => {
  const KINDS = { SCRIPT: "script", IMG: "image", INPUT: "image", LINK: "stylesheet", IFRAME: "subdocument", FRAME: "subdocument", VIDEO: "media", AUDIO: "media", SOURCE: "media", EMBED: "object", OBJECT: "object" };
  let left = 3000;
  const send = text => { if (left-- > 0) window.webkit.messageHandlers.vzshield.postMessage(text); };
  const seen = e => {
    const t = e.target, kind = t && KINDS[t.tagName];
    if (!kind) return;
    const u = t.currentSrc || t.src || t.href || t.data;
    if (typeof u == "string" && /^(https?|wss?):/.test(u)) send(JSON.stringify([u, kind]));
  };
  addEventListener("error", seen, true);
  // A frame that was stopped looks like one that has loaded.
  addEventListener("load", e => { if (e.target && KINDS[e.target.tagName] == "subdocument") seen(e); }, true);
  addEventListener("SECRET", e => { e.stopImmediatePropagation(); if (typeof e.detail == "string" && e.detail.length < 9000) send(e.detail); }, true);
})();
